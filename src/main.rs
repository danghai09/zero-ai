mod blocker;
mod dns;
mod ledger;
mod ui;
mod watchdog;

use blocker::{clear_hosts_block, get_blocked_domains};
use chrono::{Duration, Local, Utc};
use clap::{Parser, Subcommand};
use ledger::{load_ledger, save_ledger, Ledger, Session};
use ui::{
    clear_screen, enable_ansi_support, pause_enter, print_status_card, prompt_input, BOLD, CYAN,
    DIM, GREEN, RED, RESET, YELLOW,
};
use watchdog::run_daemon;

#[derive(Parser)]
#[command(name = "zero-ai", about = "Daemon khống chế AI và tích điểm thưởng")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Bắt đầu phiên cấm dùng AI
    Start {
        /// Mức độ cấm: 1 (Soft), 2 (Strict), 3 (Ironclad - Khóa cứng)
        #[arg(short, long, default_value_t = 2)]
        level: u8,
        /// Thời gian cấm (tính bằng phút)
        #[arg(short, long, default_value_t = 60)]
        minutes: i64,
        /// Bật DNS Sinkhole để chặn thêm thiết bị di động qua Wi-Fi
        #[arg(long, default_value_t = false)]
        dns: bool,
        /// Cổng UDP cho DNS Sinkhole
        #[arg(long, default_value_t = 53)]
        dns_port: u16,
        /// DNS Upstream để forward các domain bình thường
        #[arg(long, default_value = "1.1.1.1:53")]
        dns_upstream: String,
    },
    /// Dừng phiên hiện tại (Bị từ chối nếu đang ở Level 3 và chưa hết giờ)
    Stop,
    /// Xem trạng thái, cấp bậc và số điểm thưởng hiện có
    Status,
    /// Đổi điểm lấy phần thưởng tự thiết lập
    Redeem {
        /// Số điểm muốn tiêu
        points: u64,
        /// Tên phần thưởng (VD: "1 ly Matcha", "30p choi game")
        item: String,
    },
}

async fn handle_start(
    ledger: &mut Ledger,
    level: u8,
    minutes: i64,
    dns: bool,
    dns_port: u16,
    dns_upstream: String,
) {
    if !(1..=3).contains(&level) {
        eprintln!("{}Level phải từ 1 đến 3.{}", RED, RESET);
        return;
    }
    if minutes <= 0 {
        eprintln!("{}Thời gian cấm phải lớn hơn 0 phút.{}", RED, RESET);
        return;
    }
    if let Some(active) = &ledger.active_session {
        if Utc::now() < active.end_time {
            println!(
                "{}Đang có một phiên hoạt động (Level {}). Kết thúc lúc: {}{}",
                YELLOW,
                active.level,
                active
                    .end_time
                    .with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S"),
                RESET
            );
            return;
        }
    }

    let now = Utc::now();
    let session = Session {
        level,
        start_time: now,
        end_time: now + Duration::minutes(minutes),
        duration_minutes: minutes,
    };

    ledger.active_session = Some(session.clone());
    save_ledger(ledger);

    run_daemon(session, dns, dns_port, dns_upstream).await;
}

fn handle_stop(ledger: &mut Ledger) {
    if let Some(active) = &ledger.active_session {
        if active.level == 3 && Utc::now() < active.end_time {
            let remaining = (active.end_time - Utc::now()).num_minutes();
            eprintln!(
                "{}🚫 TỪ CHỐI MỞ KHÓA: Bạn đang ở Level 3 (Ironclad). Không thể hủy ngang! Còn ~{} phút nữa.{}",
                RED,
                remaining + 1,
                RESET
            );
            return;
        }
    }
    ledger.active_session = None;
    save_ledger(ledger);
    let _ = clear_hosts_block();
    println!("{}✅ Đã dừng phiên cấm AI và khôi phục mạng.{}", GREEN, RESET);
}

fn handle_redeem(ledger: &mut Ledger, points: u64, item: &str) {
    match ledger.redeem(points, item) {
        Ok(log) => {
            save_ledger(ledger);
            println!("{}🎁 Đổi thưởng thành công! {}{}", GREEN, log, RESET);
            println!("{}Số dư còn lại: {} XP{}", YELLOW, ledger.total_xp, RESET);
        }
        Err(err) => eprintln!("{}{}{}", RED, err, RESET),
    }
}

async fn run_interactive_menu() {
    loop {
        clear_screen();
        let mut ledger = load_ledger();
        print_status_card(&ledger);

        println!("{}  MENU ĐIỀU KHIỂN:{}", BOLD, RESET);
        println!("    {}[1]{} Bắt đầu phiên cai AI (chọn Level & thời gian)", CYAN, RESET);
        println!("    {}[2]{} Xem danh sách domain đang bị chặn theo Level", CYAN, RESET);
        println!("    {}[3]{} Đổi điểm XP lấy phần thưởng", CYAN, RESET);
        println!("    {}[4]{} Dừng phiên hiện tại (Stop)", CYAN, RESET);
        println!("    {}[0]{} Thoát", DIM, RESET);
        println!();

        let choice = prompt_input("  Chọn chức năng [0-4]: ");
        match choice.as_str() {
            "1" => {
                println!("\n{}  Chọn cấp độ khóa:{}", BOLD, RESET);
                println!("    [1] Level 1 (Soft)     - Chặn Web UI | Cho phép Stop | 1.0x XP/phút");
                println!("    [2] Level 2 (Strict)   - + API & Kill Local LLM | Vá hosts 3s | 2.5x XP/phút");
                println!("    [3] Level 3 (Ironclad) - + Mirror/IDE | Khóa cứng Stop & Ctrl+C | 5.0x XP/phút");

                let lvl_str = prompt_input("  Nhập Level (1-3, mặc định 2): ");
                let level: u8 = if lvl_str.is_empty() {
                    2
                } else {
                    match lvl_str.parse() {
                        Ok(v) if (1..=3).contains(&v) => v,
                        _ => {
                            println!("{}Level không hợp lệ!{}", RED, RESET);
                            pause_enter();
                            continue;
                        }
                    }
                };

                let min_str = prompt_input("  Nhập thời gian (phút, mặc định 60): ");
                let minutes: i64 = if min_str.is_empty() {
                    60
                } else {
                    match min_str.parse() {
                        Ok(v) if v > 0 => v,
                        _ => {
                            println!("{}Số phút phải lớn hơn 0!{}", RED, RESET);
                            pause_enter();
                            continue;
                        }
                    }
                };

                let dns_str = prompt_input("  Bật DNS Sinkhole chặn cả điện thoại? (y/N): ");
                let enable_dns = matches!(dns_str.to_lowercase().as_str(), "y" | "yes");

                handle_start(
                    &mut ledger,
                    level,
                    minutes,
                    enable_dns,
                    53,
                    "1.1.1.1:53".to_string(),
                )
                .await;
                pause_enter();
            }
            "2" => {
                println!();
                for lvl in 1..=3 {
                    let domains = get_blocked_domains(lvl);
                    println!(
                        "{}Level {} ({} domain):{} {}",
                        BOLD,
                        lvl,
                        domains.len(),
                        RESET,
                        domains.join(", ")
                    );
                }
                pause_enter();
            }
            "3" => {
                let pts_str = prompt_input("\n  Nhập số XP muốn đổi: ");
                let Ok(points) = pts_str.parse::<u64>() else {
                    println!("{}Số XP không hợp lệ!{}", RED, RESET);
                    pause_enter();
                    continue;
                };
                let item = prompt_input("  Nhập tên phần thưởng (VD: 1 ly Matcha): ");
                if item.is_empty() {
                    println!("{}Tên phần thưởng không được để trống!{}", RED, RESET);
                    pause_enter();
                    continue;
                }
                handle_redeem(&mut ledger, points, &item);
                pause_enter();
            }
            "4" => {
                println!();
                handle_stop(&mut ledger);
                pause_enter();
            }
            "0" | "q" | "exit" => {
                println!("Tạm biệt! Giữ vững phong độ nhé.");
                break;
            }
            _ => {
                println!("{}Lựa chọn không hợp lệ.{}", RED, RESET);
                pause_enter();
            }
        }
    }
}

#[tokio::main]
async fn main() {
    enable_ansi_support();
    let cli = Cli::parse();
    let mut ledger = load_ledger();

    match cli.command {
        None => {
            run_interactive_menu().await;
        }
        Some(Commands::Start {
            level,
            minutes,
            dns,
            dns_port,
            dns_upstream,
        }) => {
            handle_start(&mut ledger, level, minutes, dns, dns_port, dns_upstream).await;
        }
        Some(Commands::Stop) => {
            handle_stop(&mut ledger);
        }
        Some(Commands::Status) => {
            print_status_card(&ledger);
        }
        Some(Commands::Redeem { points, item }) => {
            handle_redeem(&mut ledger, points, &item);
        }
    }
}
