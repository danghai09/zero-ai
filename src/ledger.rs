use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const SECRET_SALT: &str = "ZERO_AI_ANTI_TAMPER_SALT_2026";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Session {
    pub level: f32,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub duration_minutes: i64,
    #[serde(default)]
    pub block_facebook: bool,
    #[serde(default)]
    pub persist_reboot: bool,
    #[serde(default)]
    pub enable_dns: bool,
    #[serde(default = "default_dns_port")]
    pub dns_port: u16,
    #[serde(default = "default_dns_upstream")]
    pub dns_upstream: String,
}

fn default_dns_port() -> u16 {
    53
}

fn default_dns_upstream() -> String {
    "1.1.1.1:53".to_string()
}

pub fn parse_level(input: &str) -> Option<f32> {
    match input.trim() {
        "1" | "1.0" => Some(1.0),
        "2" | "2.0" => Some(2.0),
        "2.5" => Some(2.5),
        "2.5*" => Some(2.6),
        "3" | "3.0" => Some(3.0),
        _ => None,
    }
}

pub fn format_level(level: f32) -> &'static str {
    if (level - 1.0).abs() < 0.05 {
        "1"
    } else if (level - 2.0).abs() < 0.05 {
        "2"
    } else if (level - 2.5).abs() < 0.05 {
        "2.5"
    } else if (level - 2.6).abs() < 0.05 {
        "2.5*"
    } else {
        "3"
    }
}

pub fn is_locked_level(level: f32) -> bool {
    level >= 2.49
}

pub fn is_persistent_level(level: f32) -> bool {
    (level - 2.6).abs() < 0.05
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Ledger {
    pub total_xp: u64,
    pub total_clean_minutes: u64,
    pub active_session: Option<Session>,
    pub redeemed_history: Vec<String>,
    pub signature: String,
}

impl Ledger {
    pub fn new() -> Self {
        let mut ledger = Self {
            total_xp: 0,
            total_clean_minutes: 0,
            active_session: None,
            redeemed_history: Vec::new(),
            signature: String::new(),
        };
        ledger.sign();
        ledger
    }

    pub fn compute_hash(&self) -> String {
        let mut hasher = Sha256::new();
        let session_sig = self.active_session.as_ref().map(|s| {
            format!(
                "{}:{}:{}:{}:{}:{}",
                format_level(s.level),
                s.start_time.timestamp(),
                s.end_time.timestamp(),
                s.duration_minutes,
                s.block_facebook,
                s.persist_reboot
            )
        });
        let history_sig = self.redeemed_history.join("|");
        let raw = format!(
            "{}:{}:{:?}:{}:{}",
            self.total_xp, self.total_clean_minutes, session_sig, history_sig, SECRET_SALT
        );
        hasher.update(raw.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    pub fn sign(&mut self) {
        self.signature = self.compute_hash();
    }

    pub fn verify(&self) -> bool {
        self.signature == self.compute_hash()
    }

    pub fn get_rank(&self) -> &'static str {
        match self.total_xp {
            0..=499 => "Hạng Đồng: Prompt Dependent (Còn lệ thuộc AI)",
            500..=1999 => "Hạng Bạc: Syntax Survivor (Tự lực cánh sinh)",
            2000..=4999 => "Hạng Vàng: Raw Brainpower (Não bộ thuần khiết)",
            _ => "Hạng Kim Cương: Pure Human Sovereign (Bậc thầy độc lập)",
        }
    }

    pub fn redeem(&mut self, points: u64, item: &str) -> Result<String, String> {
        if points == 0 {
            return Err("Số điểm đổi thưởng phải lớn hơn 0.".to_string());
        }
        if self.total_xp < points {
            return Err(format!(
                "Không đủ XP! Bạn cần {} XP nhưng mới có {} XP.",
                points, self.total_xp
            ));
        }
        self.total_xp -= points;
        let log = format!(
            "[{}] Đổi {} XP lấy: {}",
            Utc::now().format("%Y-%m-%d %H:%M"),
            points,
            item
        );
        self.redeemed_history.push(log.clone());
        self.sign();
        Ok(log)
    }
}

pub fn calculate_xp(minutes: i64, level: f32) -> u64 {
    let multiplier = if level < 1.5 {
        1.0
    } else if level < 2.25 {
        2.5
    } else if level < 2.55 {
        3.5
    } else if level < 2.75 {
        4.0
    } else {
        5.0
    };
    ((minutes.max(0) as f64) * multiplier).round() as u64
}

pub fn default_ledger_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base_dir = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ZeroAI");

    #[cfg(not(target_os = "windows"))]
    let base_dir = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local").join("share").join("zero-ai"))
        .unwrap_or_else(std::env::temp_dir);

    let _ = fs::create_dir_all(&base_dir);
    let new_path = base_dir.join("zero_ai_ledger.json");

    // Di chuyển dữ liệu từ file cũ trong thư mục tạm nếu có
    if !new_path.exists() {
        let legacy_path = std::env::temp_dir().join("zero_ai_ledger.json");
        if legacy_path.exists() {
            let _ = fs::copy(&legacy_path, &new_path);
        }
    }
    new_path
}

pub fn load_ledger() -> Ledger {
    load_ledger_from(&default_ledger_path())
}

pub fn save_ledger(ledger: &Ledger) {
    save_ledger_to(ledger, &default_ledger_path());
}

pub fn load_ledger_from(path: &Path) -> Ledger {
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(mut ledger) = serde_json::from_str::<Ledger>(&data) {
            if ledger.verify() {
                return ledger;
            }
            eprintln!("[CẢNH BÁO] Phát hiện chỉnh sửa file điểm trái phép! Đã reset điểm về 0.");
            ledger.total_xp = 0;
            ledger.total_clean_minutes = 0;
            ledger.sign();
            save_ledger_to(&ledger, path);
            return ledger;
        }
    }
    let fresh = Ledger::new();
    save_ledger_to(&fresh, path);
    fresh
}

pub fn save_ledger_to(ledger: &Ledger, path: &Path) {
    let mut copy = ledger.clone();
    copy.sign();
    let json = serde_json::to_string_pretty(&copy).expect("Lỗi serialize ledger");
    fs::write(path, json).expect("Không thể ghi file ledger");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ledger_sign_and_verify() {
        let mut ledger = Ledger::new();
        assert!(ledger.verify());
        ledger.total_xp = 250;
        assert!(!ledger.verify(), "Tampering XP without re-signing must fail verify");
        ledger.sign();
        assert!(ledger.verify());
    }

    #[test]
    fn test_calculate_xp_tiers() {
        assert_eq!(calculate_xp(60, 1.0), 60);
        assert_eq!(calculate_xp(60, 2.0), 150);
        assert_eq!(calculate_xp(60, 2.5), 210);
        assert_eq!(calculate_xp(60, 2.6), 240);
        assert_eq!(calculate_xp(90, 3.0), 450);
        assert_eq!(calculate_xp(-10, 3.0), 0);
    }

    #[test]
    fn test_redeem_flow() {
        let mut ledger = Ledger::new();
        ledger.total_xp = 500;
        ledger.sign();

        assert!(ledger.redeem(600, "Game").is_err());
        let ok = ledger.redeem(300, "1 ly Matcha Latte");
        assert!(ok.is_ok());
        assert_eq!(ledger.total_xp, 200);
        assert_eq!(ledger.redeemed_history.len(), 1);
        assert!(ledger.verify());
    }

    #[test]
    fn test_tamper_detection_on_disk() {
        let mut temp_path = std::env::temp_dir();
        temp_path.push("zero_ai_test_tamper.json");
        let _ = fs::remove_file(&temp_path);

        let mut ledger = Ledger::new();
        ledger.total_xp = 1000;
        save_ledger_to(&ledger, &temp_path);

        // Simulate user manually editing total_xp in JSON
        let raw = fs::read_to_string(&temp_path).unwrap();
        let tampered = raw.replace("1000", "999999");
        fs::write(&temp_path, tampered).unwrap();

        let loaded = load_ledger_from(&temp_path);
        assert_eq!(loaded.total_xp, 0);
        assert!(loaded.verify());

        let _ = fs::remove_file(&temp_path);
    }
}
