use crate::blocker::{apply_hosts_block, clear_hosts_block, kill_local_ai_processes};
use crate::dns::run_dns_sinkhole;
use crate::ledger::{calculate_xp, load_ledger, save_ledger, Session};
use chrono::{Local, Utc};
use sysinfo::System;
use tokio::time::{sleep, Duration as TokioDuration};

pub async fn run_daemon(
    session: Session,
    enable_dns: bool,
    dns_port: u16,
    dns_upstream: String,
) {
    let mut sys = System::new();
    println!(
        "🔒 Đã kích hoạt chế độ CẤM AI (Level {}) trong {} phút.",
        session.level, session.duration_minutes
    );
    println!(
        "⏳ Kết thúc lúc: {}",
        session.end_time.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S")
    );

    let dns_handle = if enable_dns {
        let level = session.level;
        Some(tokio::spawn(async move {
            run_dns_sinkhole(level, dns_port, dns_upstream).await;
        }))
    } else {
        None
    };

    loop {
        let now = Utc::now();
        if now >= session.end_time {
            let _ = clear_hosts_block();
            let mut ledger = load_ledger();
            let earned_xp = calculate_xp(session.duration_minutes, session.level);
            ledger.total_xp += earned_xp;
            ledger.total_clean_minutes += session.duration_minutes.max(0) as u64;
            ledger.active_session = None;
            save_ledger(&ledger);

            println!("\n🎉 HOÀN THÀNH PHIÊN CAI AI!");
            println!("✨ Điểm thưởng nhận được: +{} XP", earned_xp);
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

        // Watchdog: Ép lại file hosts nếu bị sửa tay
        if let Err(e) = apply_hosts_block(session.level) {
            eprintln!(
                "[LỖI QUYỀN TRUY CẬP] Hãy chạy chương trình với quyền Administrator/sudo: {}",
                e
            );
            let mut ledger = load_ledger();
            ledger.active_session = None;
            save_ledger(&ledger);
            break;
        }

        // Level >= 2: Diệt tiến trình Local LLM
        if session.level >= 2 {
            kill_local_ai_processes(&mut sys);
        }

        tokio::select! {
            _ = sleep(TokioDuration::from_secs(3)) => {}
            _ = tokio::signal::ctrl_c() => {
                if session.level == 3 && Utc::now() < session.end_time {
                    let rem = (session.end_time - Utc::now()).num_minutes() + 1;
                    eprintln!(
                        "\n🚫 TỪ CHỐI THOÁT (Level 3 - Ironclad): Không thể hủy ngang bằng Ctrl+C! Còn ~{} phút.",
                        rem
                    );
                } else {
                    let mut ledger = load_ledger();
                    ledger.active_session = None;
                    save_ledger(&ledger);
                    let _ = clear_hosts_block();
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
