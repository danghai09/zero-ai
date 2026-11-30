use std::fs;
use sysinfo::{ProcessesToUpdate, System};

pub const MARKER_START: &str = "# >>> ZERO-AI-BLOCK-START";
pub const MARKER_END: &str = "# <<< ZERO-AI-BLOCK-END";

pub fn hosts_file_path() -> &'static str {
    #[cfg(target_os = "windows")]
    return r"C:\Windows\System32\drivers\etc\hosts";
    #[cfg(not(target_os = "windows"))]
    return "/etc/hosts";
}

pub fn get_blocked_domains(level: u8) -> Vec<&'static str> {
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
    ];

    if level >= 2 {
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

    if level >= 3 {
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

pub fn is_domain_blocked(domain: &str, level: u8) -> bool {
    let normalized = domain.trim_end_matches('.').to_lowercase();
    if normalized.is_empty() {
        return false;
    }
    get_blocked_domains(level).iter().any(|&blocked| {
        normalized == blocked || normalized.ends_with(&format!(".{}", blocked))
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

pub fn build_hosts_content(existing: &str, level: u8) -> String {
    let clean_content = remove_block_section(existing);
    let domains = get_blocked_domains(level);
    let mut block_section = format!("\n{}\n", MARKER_START);
    for domain in domains {
        block_section.push_str(&format!("0.0.0.0 {}\n::1 {}\n", domain, domain));
    }
    block_section.push_str(&format!("{}\n", MARKER_END));
    format!("{}{}", clean_content.trim_end(), block_section)
}

/// Ghi đè file hosts an toàn (trả về true nếu file có thay đổi / được vá lại)
pub fn apply_hosts_block(level: u8) -> std::io::Result<bool> {
    let path = hosts_file_path();
    let content = fs::read_to_string(path).unwrap_or_default();
    let desired = build_hosts_content(&content, level);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_domain_levels() {
        assert!(is_domain_blocked("chatgpt.com", 1));
        assert!(is_domain_blocked("sub.chatgpt.com", 1));
        assert!(!is_domain_blocked("api.openai.com", 1));
        assert!(is_domain_blocked("api.openai.com", 2));
        assert!(!is_domain_blocked("cursor.sh", 2));
        assert!(is_domain_blocked("cursor.sh", 3));
        assert!(!is_domain_blocked("rust-lang.org", 3));
    }

    #[test]
    fn test_hosts_section_roundtrip() {
        let original = "127.0.0.1 localhost\n::1 localhost\n";
        let blocked = build_hosts_content(original, 2);
        assert!(blocked.contains(MARKER_START));
        assert!(blocked.contains("0.0.0.0 api.openai.com"));
        assert!(blocked.contains("127.0.0.1 localhost"));

        let restored = format!("{}\n", remove_block_section(&blocked).trim_end());
        assert_eq!(restored, original);
    }
}
