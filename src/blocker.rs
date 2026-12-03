use std::fs;
use std::process::Command;
use sysinfo::{ProcessesToUpdate, System};

pub const MARKER_START: &str = "# >>> ZERO-AI-BLOCK-START";
pub const MARKER_END: &str = "# <<< ZERO-AI-BLOCK-END";

pub fn hosts_file_path() -> &'static str {
    #[cfg(target_os = "windows")]
    return r"C:\Windows\System32\drivers\etc\hosts";
    #[cfg(not(target_os = "windows"))]
    return "/etc/hosts";
}

pub fn get_blocked_domains(level: f32) -> Vec<&'static str> {
    let mut domains = vec![
        "chatgpt.com",
        "chat.openai.com",
        "claude.ai",
        "gemini.google.com",
        "aistudio.google.com",
        "perplexity.ai",
        "www.perplexity.ai",
        "poe.com",
        "deepseek.com",
        "www.deepseek.com",
        "chat.deepseek.com",
        "copilot.microsoft.com",
        "grok.com",
        "chat.qwen.ai",
        "mistral.ai",
        "chat.mistral.ai",
        "google.com",
        "www.google.com",
        "notebook.google.com",
        "notebooklm.google.com",
    ];

    if level >= 2.0 {
        domains.extend_from_slice(&[
            "api.openai.com",
            "api.anthropic.com",
            "generativelanguage.googleapis.com",
            "api.deepseek.com",
            "api.together.xyz",
            "api.groq.com",
            "openrouter.ai",
        ]);
    }

    if level >= 3.0 {
        domains.extend_from_slice(&[
            "huggingface.co",
            "character.ai",
            "you.com",
            "phind.com",
            "v0.dev",
            "bolt.new",
            "cursor.sh",
        ]);
    }

    domains
}

pub const FACEBOOK_DOMAINS: &[&str] = &[
    "facebook.com",
    "www.facebook.com",
    "m.facebook.com",
    "web.facebook.com",
    "fb.com",
    "www.fb.com",
];

pub fn get_effective_blocked_domains(level: f32, block_facebook: bool) -> Vec<&'static str> {
    let mut domains = get_blocked_domains(level);
    if block_facebook {
        domains.extend_from_slice(FACEBOOK_DOMAINS);
    }
    domains
}

pub fn is_domain_blocked(domain: &str, level: f32, block_facebook: bool) -> bool {
    let normalized = domain.trim_end_matches('.').to_lowercase();
    if normalized.is_empty() {
        return false;
    }
    get_effective_blocked_domains(level, block_facebook)
        .iter()
        .any(|&blocked| {
            if blocked == "google.com" {
                normalized == blocked
            } else {
                normalized == blocked || normalized.ends_with(&format!(".{}", blocked))
            }
        })
}

pub fn remove_block_section(content: &str) -> String {
    let mut result = String::new();
    let mut skipping = false;
    for line in content.lines() {
        if line.trim() == MARKER_START {
            skipping = true;
            continue;
        }
        if line.trim() == MARKER_END {
            skipping = false;
            continue;
        }
        if !skipping {
            result.push_str(line);
            result.push('\n');
        }
    }
    result
}

pub fn build_hosts_content(existing: &str, level: f32, block_facebook: bool) -> String {
    let clean_content = remove_block_section(existing);
    let domains = get_effective_blocked_domains(level, block_facebook);
    let mut block_section = format!("\n{}\n", MARKER_START);
    for domain in domains {
        block_section.push_str(&format!("0.0.0.0 {}\n::1 {}\n", domain, domain));
    }
    block_section.push_str(&format!("{}\n", MARKER_END));
    format!("{}{}", clean_content.trim_end(), block_section)
}

/// Ghi đè file hosts an toàn (trả về true nếu file có thay đổi / được vá lại)
pub fn apply_hosts_block(level: f32, block_facebook: bool) -> std::io::Result<bool> {
    let path = hosts_file_path();
    let content = fs::read_to_string(path).unwrap_or_default();
    let desired = build_hosts_content(&content, level, block_facebook);
    if content != desired {
        fs::write(path, desired)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn clear_hosts_block() -> std::io::Result<()> {
    let path = hosts_file_path();
    let content = fs::read_to_string(path).unwrap_or_default();
    let clean_content = remove_block_section(&content);
    let desired = format!("{}\n", clean_content.trim_end());
    if content != desired {
        fs::write(path, desired)?;
    }
    Ok(())
}

/// Diệt các tiến trình chạy AI offline trên máy
pub fn kill_local_ai_processes(sys: &mut System) -> Vec<String> {
    let targets = ["ollama", "lmstudio", "llama-server", "jan", "koboldcpp"];
    let mut killed = Vec::new();
    sys.refresh_processes(ProcessesToUpdate::All);
    for (_pid, process) in sys.processes() {
        let proc_name = process.name().to_string_lossy().to_lowercase();
        if targets.iter().any(|&t| proc_name.contains(t)) && process.kill() {
            killed.push(proc_name);
        }
    }
    killed
}

const AUTOSTART_TASK_NAME: &str = "ZeroAI-Watchdog";

/// Đăng ký tự động chạy lại `zero-ai resume` khi đăng nhập Windows (yêu cầu quyền Admin)
pub fn enable_autostart() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let task_cmd = format!("\"{}\" resume", exe.display());
        let output = Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                AUTOSTART_TASK_NAME,
                "/TR",
                &task_cmd,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .output()
            .map_err(|e| format!("Không thể gọi schtasks: {}", e))?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("schtasks lỗi: {}", err.trim()));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Tự khởi động sau reboot hiện mới hỗ trợ tự động trên Windows (Task Scheduler).".to_string())
    }
}

/// Gỡ bỏ tác vụ tự động chạy khi hoàn thành hoặc dừng phiên
pub fn disable_autostart() {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
            .output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_domain_levels() {
        assert!(is_domain_blocked("chatgpt.com", 1.0, false));
        assert!(is_domain_blocked("sub.chatgpt.com", 1.0, false));
        assert!(!is_domain_blocked("api.openai.com", 1.0, false));
        assert!(is_domain_blocked("api.openai.com", 2.0, false));
        assert!(is_domain_blocked("api.openai.com", 2.5, false));
        assert!(!is_domain_blocked("cursor.sh", 2.0, false));
        assert!(!is_domain_blocked("cursor.sh", 2.5, false));
        assert!(is_domain_blocked("cursor.sh", 3.0, false));
        assert!(!is_domain_blocked("rust-lang.org", 3.0, false));
        assert!(!is_domain_blocked("facebook.com", 3.0, false));
        assert!(is_domain_blocked("facebook.com", 1.0, true));
        assert!(is_domain_blocked("m.facebook.com", 1.0, true));
        assert!(is_domain_blocked("google.com", 1.0, false));
        assert!(is_domain_blocked("www.google.com", 1.0, false));
        assert!(is_domain_blocked("notebook.google.com", 1.0, false));
        assert!(!is_domain_blocked("mail.google.com", 3.0, true));
        assert!(!is_domain_blocked("drive.google.com", 3.0, true));
        assert!(!is_domain_blocked("docs.google.com", 3.0, true));
    }

    #[test]
    fn test_hosts_section_roundtrip() {
        let original = "127.0.0.1 localhost\n::1 localhost\n";
        let blocked = build_hosts_content(original, 2.5, true);
        assert!(blocked.contains(MARKER_START));
        assert!(blocked.contains("0.0.0.0 api.openai.com"));
        assert!(blocked.contains("0.0.0.0 facebook.com"));
        assert!(blocked.contains("127.0.0.1 localhost"));

        let restored = format!("{}\n", remove_block_section(&blocked).trim_end());
        assert_eq!(restored, original);
    }
}
