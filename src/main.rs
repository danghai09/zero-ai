mod blocker;
mod dns;
mod ledger;
mod watchdog;

use blocker::clear_hosts_block;
use chrono::{Duration, Local, Utc};
use clap::{Parser, Subcommand};
use ledger::{load_ledger, save_ledger, Session};
use watchdog::run_daemon;

#[derive(Parser)]
#[command(name = "zero-ai", about = "Daemon khống chế AI và tích điểm thưởng")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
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

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let mut ledger = load_ledger();

    match cli.command {
        Commands::Start {
            level,
            minutes,
            dns,
            dns_port,
            dns_upstream,
        } => {
            if !(1..=3).contains(&level) {
                eprintln!("Level phải từ 1 đến 3.");
                return;
            }
            if minutes <= 0 {
                eprintln!("Thời gian cấm phải lớn hơn 0 phút.");
                return;
            }
            if let Some(active) = &ledger.active_session {
                if Utc::now() < active.end_time {
                    println!(
                        "Đang có một phiên hoạt động (Level {}). Kết thúc lúc: {}",
                        active.level,
                        active.end_time.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S")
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
            save_ledger(&ledger);

            run_daemon(session, dns, dns_port, dns_upstream).await;
        }

        Commands::Stop => {
            if let Some(active) = &ledger.active_session {
                if active.level == 3 && Utc::now() < active.end_time {
                    let remaining = (active.end_time - Utc::now()).num_minutes();
                    eprintln!(
                        "🚫 TỪ CHỐI MỞ KHÓA: Bạn đang ở Level 3 (Ironclad). Không thể hủy ngang! Còn {} phút nữa.",
                        remaining + 1
                    );
                    return;
                }
            }
            ledger.active_session = None;
            save_ledger(&ledger);
            let _ = clear_hosts_block();
            println!("Đã dừng phiên cấm AI và khôi phục mạng.");
        }

        Commands::Status => {
            println!("=== HỒ SƠ ZERO-AI ===");
            println!("Cấp bậc       : {}", ledger.get_rank());
            println!("Tổng điểm XP  : {} XP", ledger.total_xp);
            println!("Thời gian sạch: {} phút", ledger.total_clean_minutes);
            if let Some(active) = &ledger.active_session {
                if Utc::now() < active.end_time {
                    let rem = (active.end_time - Utc::now()).num_minutes();
                    println!(
                        "Trạng thái    : ĐANG KHÓA (Level {}) - Còn lại ~{} phút",
                        active.level,
                        rem + 1
                    );
                } else {
                    println!("Trạng thái    : Tự do (phiên cũ đã hết hạn)");
                }
            } else {
                println!("Trạng thái    : Tự do");
            }
            if !ledger.redeemed_history.is_empty() {
                println!("Lịch sử đổi thưởng gần đây:");
                for entry in ledger.redeemed_history.iter().rev().take(5) {
                    println!("  - {}", entry);
                }
            }
        }

        Commands::Redeem { points, item } => {
            match ledger.redeem(points, &item) {
                Ok(log) => {
                    save_ledger(&ledger);
                    println!("🎁 Đổi thưởng thành công! {}", log);
                    println!("Số dư còn lại: {} XP", ledger.total_xp);
                }
                Err(err) => eprintln!("{}", err),
            }
        }
    }
}
