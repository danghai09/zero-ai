use crate::ledger::{calculate_xp, format_level, is_locked_level, Ledger, Session};
use chrono::{Local, Utc};
use std::io::{self, Write};

pub const RESET: &str = "\x1b[0m";
pub const BOLD: &str = "\x1b[1m";
pub const DIM: &str = "\x1b[2m";
pub const RED: &str = "\x1b[91m";
pub const GREEN: &str = "\x1b[92m";
pub const YELLOW: &str = "\x1b[93m";
pub const BLUE: &str = "\x1b[94m";
pub const MAGENTA: &str = "\x1b[95m";
pub const CYAN: &str = "\x1b[96m";

/// Bật hỗ trợ ANSI escape codes trên Windows Console (conhost / PowerShell)
pub fn enable_ansi_support() {
    #[cfg(target_os = "windows")]
    unsafe {
        const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
        const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
        extern "system" {
            fn GetStdHandle(nStdHandle: u32) -> isize;
            fn GetConsoleMode(hConsoleHandle: isize, lpMode: *mut u32) -> i32;
            fn SetConsoleMode(hConsoleHandle: isize, dwMode: u32) -> i32;
        }
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle != 0 && handle != -1 {
            let mut mode: u32 = 0;
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

pub fn clear_screen() {
    print!("\x1b[2J\x1b[H");
    let _ = io::stdout().flush();
}

pub fn format_duration_hms(total_secs: i64) -> String {
    let secs = total_secs.max(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    if days > 0 {
        format!("{} ngày {:02}:{:02}:{:02}", days, h, m, s)
    } else {
        format!("{:02}:{:02}:{:02}", h, m, s)
    }
}

pub fn format_minutes_human(mins: u64) -> String {
    let h = mins / 60;
    let m = mins % 60;
    if h > 0 {
        format!("{} giờ {} phút", h, m)
    } else {
        format!("{} phút", m)
    }
}

pub fn progress_bar(ratio: f64, width: usize) -> String {
    let clamped = ratio.clamp(0.0, 1.0);
    let filled = (clamped * (width as f64)).round() as usize;
    let empty = width.saturating_sub(filled);
    format!(
        "{}{}{}{}{}",
        GREEN,
        "█".repeat(filled),
        DIM,
        "░".repeat(empty),
        RESET
    )
}

pub fn level_badge(level: f32) -> String {
    match format_level(level) {
        "1" => format!("{}LEVEL 1 (SOFT - 1.0x XP){}", CYAN, RESET),
        "2" => format!("{}LEVEL 2 (STRICT - 2.5x XP){}", YELLOW, RESET),
        "2.5" => format!("{}LEVEL 2.5 (STRICT LOCKED - 3.5x XP){}", RED, RESET),
        "2.5*" => format!("{}LEVEL 2.5* (MULTI-DAY REBOOT LOCK - 4.0x XP){}", MAGENTA, RESET),
        _ => format!("{}LEVEL 3 (IRONCLAD - 5.0x XP){}", RED, RESET),
    }
}

pub fn next_rank_info(xp: u64) -> (&'static str, u64, u64) {
    match xp {
        0..=499 => ("Hạng Bạc", xp, 500),
        500..=1999 => ("Hạng Vàng", xp - 500, 1500),
        2000..=4999 => ("Hạng Kim Cương", xp - 2000, 3000),
        _ => ("Đỉnh cao tối thượng", 1, 1),
    }
}

pub fn print_status_card(ledger: &Ledger) {
    let (next_name, cur_in_tier, tier_span) = next_rank_info(ledger.total_xp);
    let ratio = (cur_in_tier as f64) / (tier_span as f64);

    println!();
    println!(
        "{}{}╔══════════════════════════════════════════════════════════════╗{}",
        BOLD, CYAN, RESET
    );
    println!(
        "{}{}║                  ZERO-AI // HỒ SƠ CHIẾN BINH                 ║{}",
        BOLD, CYAN, RESET
    );
    println!(
        "{}{}╚══════════════════════════════════════════════════════════════╝{}",
        BOLD, CYAN, RESET
    );
    println!(
        "  {}Cấp bậc       :{} {}{}{}",
        DIM,
        RESET,
        BOLD,
        ledger.get_rank(),
        RESET
    );
    println!(
        "  {}Tổng điểm XP  :{} {}{} XP{}",
        DIM, RESET, YELLOW, ledger.total_xp, RESET
    );
    if ledger.total_xp < 5000 {
        println!(
            "  {}Tiến độ lên   :{} [{}] {:.0}% -> {}",
            DIM,
            RESET,
            progress_bar(ratio, 22),
            ratio * 100.0,
            next_name
        );
    } else {
        println!(
            "  {}Tiến độ lên   :{} [{}] ĐÃ ĐẠT HẠNG CAO NHẤT",
            DIM,
            RESET,
            progress_bar(1.0, 22)
        );
    }
    println!(
        "  {}Thời gian sạch:{} {}{}{}",
        DIM,
        RESET,
        GREEN,
        format_minutes_human(ledger.total_clean_minutes),
        RESET
    );

    if let Some(active) = &ledger.active_session {
        let now = Utc::now();
        if now < active.end_time {
            let rem_secs = (active.end_time - now).num_seconds();
            println!(
                "  {}Trạng thái    :{} {}ĐANG KHÓA{} ({}) - Còn {}",
                DIM,
                RESET,
                RED,
                RESET,
                level_badge(active.level),
                format_duration_hms(rem_secs)
            );
        } else {
            println!(
                "  {}Trạng thái    :{} {}Tự do{} (phiên cũ đã hết hạn)",
                DIM, RESET, GREEN, RESET
            );
        }
    } else {
        println!(
            "  {}Trạng thái    :{} {}Tự do{}",
            DIM, RESET, GREEN, RESET
        );
    }

    if !ledger.redeemed_history.is_empty() {
        println!("\n  {}Lịch sử đổi thưởng gần đây:{}", BOLD, RESET);
        for entry in ledger.redeemed_history.iter().rev().take(5) {
            println!("    {}•{} {}", MAGENTA, RESET, entry);
        }
    }
    println!();
}

pub struct LiveStats {
    pub domain_count: usize,
    pub hosts_repairs: u64,
    pub killed_procs: u64,
    pub dns_enabled: bool,
    pub dns_port: u16,
    pub dns_blocked: u64,
    pub logs: Vec<String>,
}

pub fn render_live_dashboard(session: &Session, stats: &LiveStats) {
    let now = Utc::now();
    let total_secs = (session.end_time - session.start_time).num_seconds().max(1);
    let remaining_secs = (session.end_time - now).num_seconds().max(0);
    let elapsed_secs = total_secs - remaining_secs;
    let ratio = (elapsed_secs as f64) / (total_secs as f64);
    let projected_xp = calculate_xp(session.duration_minutes, session.level);

    clear_screen();
    println!(
        "{}{}╔══════════════════════════════════════════════════════════════╗{}",
        BOLD, BLUE, RESET
    );
    println!(
        "{}{}║            ZERO-AI WATCHDOG // GIÁM SÁT TRỰC TIẾP            ║{}",
        BOLD, BLUE, RESET
    );
    println!(
        "{}{}╚══════════════════════════════════════════════════════════════╝{}",
        BOLD, BLUE, RESET
    );
    println!("  Chế độ       : {}", level_badge(session.level));
    let dur_display = if session.duration_minutes >= 1440 && session.duration_minutes % 1440 == 0 {
        format!("{} ngày ({} phút)", session.duration_minutes / 1440, session.duration_minutes)
    } else {
        format!("{} phút", session.duration_minutes)
    };
    println!(
        "  Thời lượng   : {} (kết thúc lúc {})",
        dur_display,
        session
            .end_time
            .with_timezone(&Local)
            .format("%H:%M:%S %d/%m")
    );
    println!(
        "  Còn lại      : {}{}{}   [{}] {:>5.1}%",
        BOLD,
        format_duration_hms(remaining_secs),
        RESET,
        progress_bar(ratio, 24),
        ratio * 100.0
    );
    println!(
        "  Thưởng dự kiến: {}+{} XP{} (khi đếm ngược về 00:00:00)",
        YELLOW, projected_xp, RESET
    );
    println!();
    println!("  {}Trạng thái lá chắn:{}", BOLD, RESET);
    let fb_label = if session.block_facebook {
        " + Facebook"
    } else {
        ""
    };
    println!(
        "    {}●{} Hosts Blocker : {}ĐANG BẬT{} ({} domain{} | đã tự vá {} lần)",
        GREEN, RESET, GREEN, RESET, stats.domain_count, fb_label, stats.hosts_repairs
    );
    if session.level >= 2.0 {
        println!(
            "    {}●{} Local LLM Kill: {}ĐANG BẬT{} (đã chặn {} tiến trình)",
            GREEN, RESET, GREEN, RESET, stats.killed_procs
        );
    } else {
        println!(
            "    {}○{} Local LLM Kill: {}TẮT{} (chỉ bật từ Level 2)",
            DIM, RESET, DIM, RESET
        );
    }
    if stats.dns_enabled {
        println!(
            "    {}●{} DNS Sinkhole  : {}ĐANG CHẠY{} (UDP :{} | đã chặn {} truy vấn)",
            GREEN, RESET, GREEN, RESET, stats.dns_port, stats.dns_blocked
        );
    } else {
        println!(
            "    {}○{} DNS Sinkhole  : {}TẮT{} (thêm --dns để chặn cả điện thoại)",
            DIM, RESET, DIM, RESET
        );
    }
    if session.persist_reboot {
        println!(
            "    {}●{} Reboot Guard  : {}ĐANG BẬT{} (tắt máy bật lại vẫn tự chạy tiếp)",
            GREEN, RESET, GREEN, RESET
        );
    }

    println!();
    if is_locked_level(session.level) {
        println!(
            "  {}🔒 KHÓA CỨNG (Level {}): Lệnh 'stop' và Ctrl+C đều bị khóa cứng!{}",
            RED,
            format_level(session.level),
            RESET
        );
    } else {
        println!(
            "  {}💡 Nhấn Ctrl+C hoặc chạy 'zero-ai stop' ở cửa sổ khác để hủy (mất XP).{}",
            DIM, RESET
        );
    }

    println!("\n  {}Nhật ký hoạt động gần đây:{}", BOLD, RESET);
    if stats.logs.is_empty() {
        println!("    {}Chưa có sự kiện bất thường — Hệ thống đang sạch.{}", DIM, RESET);
    } else {
        for line in stats.logs.iter().rev().take(6).rev() {
            println!("    {}", line);
        }
    }
    let _ = io::stdout().flush();
}

pub fn prompt_input(label: &str) -> String {
    print!("{}{}{}", CYAN, label, RESET);
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
    buf.trim().to_string()
}

pub fn pause_enter() {
    let _ = prompt_input("\nNhấn Enter để tiếp tục...");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_duration_hms() {
        assert_eq!(format_duration_hms(3661), "01:01:01");
        assert_eq!(format_duration_hms(0), "00:00:00");
        assert_eq!(format_duration_hms(-5), "00:00:00");
    }

    #[test]
    fn test_format_minutes_human() {
        assert_eq!(format_minutes_human(45), "45 phút");
        assert_eq!(format_minutes_human(90), "1 giờ 30 phút");
    }
}
