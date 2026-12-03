use crate::blocker::{
    apply_hosts_block, clear_hosts_block, disable_autostart, get_effective_blocked_domains,
    kill_local_ai_processes,
};
use crate::dns::run_dns_sinkhole;
use crate::ledger::{
    calculate_xp, format_level, is_locked_level, load_ledger, save_ledger, Session,
};
use crate::ui::{render_live_dashboard, LiveStats, BOLD, GREEN, RESET, YELLOW};
use chrono::{Local, Utc};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use sysinfo::System;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration as TokioDuration};

fn push_log(logs: &mut Vec<String>, msg: String) {
    let ts = Local::now().format("%H:%M:%S");
    logs.push(format!("[{}] {}", ts, msg));
    if logs.len() > 30 {
        logs.remove(0);
    }
}

pub async fn run_daemon(
    session: Session,
    enable_dns: bool,
    dns_port: u16,
    dns_upstream: String,
) {
    let mut sys = System::new();
    let dns_blocked = Arc::new(AtomicU64::new(0));
    let (log_tx, mut log_rx) = mpsc::unbounded_channel::<String>();

    let dns_handle = if enable_dns {
        let level = session.level;
        let block_facebook = session.block_facebook;
        let counter = Arc::clone(&dns_blocked);
        let tx = log_tx.clone();
        Some(tokio::spawn(async move {
            run_dns_sinkhole(level, block_facebook, dns_port, dns_upstream, counter, tx).await;
        }))
    } else {
        None
    };

    let mut stats = LiveStats {
        domain_count: get_effective_blocked_domains(session.level, session.block_facebook).len(),
        hosts_repairs: 0,
        killed_procs: 0,
        dns_enabled: enable_dns,
        dns_port,
        dns_blocked: 0,
        logs: Vec::new(),
    };

    let mut tick: u64 = 0;

    loop {
        let now = Utc::now();
        if now >= session.end_time {
            let _ = clear_hosts_block();
            if session.persist_reboot {
                disable_autostart();
            }
            let mut ledger = load_ledger();
            let earned_xp = calculate_xp(session.duration_minutes, session.level);
            ledger.total_xp += earned_xp;
            ledger.total_clean_minutes += session.duration_minutes.max(0) as u64;
            ledger.active_session = None;
            save_ledger(&ledger);

            println!("\n{}{}🎉 HOÀN THÀNH PHIÊN CAI AI!{}", BOLD, GREEN, RESET);
            println!("{}✨ Điểm thưởng nhận được: +{} XP{}", YELLOW, earned_xp, RESET);
            println!(
                "🏆 Tổng điểm hiện tại: {} XP ({})",
                ledger.total_xp,
                ledger.get_rank()
            );
            break;
        }

        // Kiểm tra xem người dùng có bấm Stop (ở Level 1-2) từ terminal khác không
        let current_ledger = load_ledger();
        if current_ledger.active_session.is_none() {
            let _ = clear_hosts_block();
            println!("\n⚠️ Phiên đã bị hủy sớm. Không nhận được XP.");
            break;
        }

        // Thực thi watchdog mỗi 3 giây (và ngay ở tick 0)
        if tick % 3 == 0 {
            match apply_hosts_block(session.level, session.block_facebook) {
                Ok(true) => {
                    if tick > 0 {
                        stats.hosts_repairs += 1;
                        push_log(
                            &mut stats.logs,
                            "🛡️ Phát hiện file hosts bị sửa — đã tự động vá lại!".to_string(),
                        );
                    } else {
                        push_log(
                            &mut stats.logs,
                            format!("🔒 Đã áp dụng chặn {} domain vào hosts.", stats.domain_count),
                        );
                    }
                }
                Ok(false) => {}
                Err(e) => {
                    eprintln!(
                        "\n[LỖI QUYỀN TRUY CẬP] Hãy chạy chương trình với quyền Administrator/sudo: {}",
                        e
                    );
                    let mut ledger = load_ledger();
                    ledger.active_session = None;
                    save_ledger(&ledger);
                    break;
                }
            }

            if session.level >= 2.0 {
                let killed = kill_local_ai_processes(&mut sys);
                for proc_name in killed {
                    stats.killed_procs += 1;
                    push_log(
                        &mut stats.logs,
                        format!("💀 Đã buộc dừng tiến trình LLM: {}", proc_name),
                    );
                }
            }
        }

        // Nhận log mới từ DNS Sinkhole nếu có
        while let Ok(msg) = log_rx.try_recv() {
            push_log(&mut stats.logs, msg);
        }
        stats.dns_blocked = dns_blocked.load(Ordering::Relaxed);

        render_live_dashboard(&session, &stats);
        tick = tick.wrapping_add(1);

        tokio::select! {
            _ = sleep(TokioDuration::from_secs(1)) => {}
            _ = tokio::signal::ctrl_c() => {
                if is_locked_level(session.level) && Utc::now() < session.end_time {
                    let rem = (session.end_time - Utc::now()).num_minutes() + 1;
                    push_log(
                        &mut stats.logs,
                        format!(
                            "🚫 Chặn Ctrl+C (Level {})! Còn ~{} phút.",
                            format_level(session.level),
                            rem
                        ),
                    );
                } else {
                    let mut ledger = load_ledger();
                    ledger.active_session = None;
                    save_ledger(&ledger);
                    let _ = clear_hosts_block();
                    if session.persist_reboot {
                        disable_autostart();
                    }
                    println!("\n⚠️ Đã dừng phiên qua Ctrl+C và khôi phục mạng. Không nhận được XP.");
                    break;
                }
            }
        }
    }

    if let Some(handle) = dns_handle {
        handle.abort();
    }
}
