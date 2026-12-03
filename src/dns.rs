use crate::blocker::is_domain_blocked;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{timeout, Duration};

const DNS_HEADER_LEN: usize = 12;
const QTYPE_A: u16 = 1;
const QTYPE_AAAA: u16 = 28;

/// Trích xuất tên miền (QNAME), QTYPE và vị trí kết thúc Question section từ gói tin DNS.
pub fn parse_dns_question(packet: &[u8]) -> Option<(String, u16, usize)> {
    if packet.len() < DNS_HEADER_LEN + 5 {
        return None;
    }

    let mut pos = DNS_HEADER_LEN;
    let mut labels = Vec::new();

    loop {
        if pos >= packet.len() {
            return None;
        }
        let len = packet[pos] as usize;
        pos += 1;
        if len == 0 {
            break;
        }
        if len > 63 || pos + len > packet.len() {
            return None;
        }
        let label = std::str::from_utf8(&packet[pos..pos + len]).ok()?;
        labels.push(label.to_lowercase());
        pos += len;
    }

    if pos + 4 > packet.len() {
        return None;
    }

    let qtype = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
    let question_end = pos + 4; // QTYPE (2) + QCLASS (2)
    Some((labels.join("."), qtype, question_end))
}

/// Tạo gói tin trả lời DNS Sinkhole trỏ về 0.0.0.0 (A) hoặc :: (AAAA)
pub fn build_sinkhole_response(query: &[u8], qtype: u16, question_end: usize) -> Vec<u8> {
    let mut resp = Vec::with_capacity(question_end + 32);

    // Header (12 bytes)
    resp.extend_from_slice(&query[0..2]); // Transaction ID
    let rd = query[2] & 0x01;
    resp.push(0x81 | rd); // QR=1 (Response), AA=0, TC=0, RD copied
    resp.push(0x80); // RA=1, RCODE=0 (NoError)
    resp.extend_from_slice(&[0x00, 0x01]); // QDCOUNT = 1
    let ancount: u16 = if qtype == QTYPE_A || qtype == QTYPE_AAAA { 1 } else { 0 };
    resp.extend_from_slice(&ancount.to_be_bytes()); // ANCOUNT
    resp.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // NSCOUNT = 0, ARCOUNT = 0

    // Question section
    resp.extend_from_slice(&query[DNS_HEADER_LEN..question_end]);

    // Answer section (pointer 0xC00C -> offset 12)
    if qtype == QTYPE_A {
        resp.extend_from_slice(&[0xC0, 0x0C]); // NAME pointer
        resp.extend_from_slice(&QTYPE_A.to_be_bytes()); // TYPE A
        resp.extend_from_slice(&[0x00, 0x01]); // CLASS IN
        resp.extend_from_slice(&60u32.to_be_bytes()); // TTL = 60s
        resp.extend_from_slice(&4u16.to_be_bytes()); // RDLENGTH = 4
        resp.extend_from_slice(&[0, 0, 0, 0]); // 0.0.0.0
    } else if qtype == QTYPE_AAAA {
        resp.extend_from_slice(&[0xC0, 0x0C]); // NAME pointer
        resp.extend_from_slice(&QTYPE_AAAA.to_be_bytes()); // TYPE AAAA
        resp.extend_from_slice(&[0x00, 0x01]); // CLASS IN
        resp.extend_from_slice(&60u32.to_be_bytes()); // TTL = 60s
        resp.extend_from_slice(&16u16.to_be_bytes()); // RDLENGTH = 16
        resp.extend_from_slice(&[0u8; 16]); // ::
    }

    resp
}

pub async fn run_dns_sinkhole(
    level: f32,
    block_facebook: bool,
    port: u16,
    upstream: String,
    blocked_counter: Arc<AtomicU64>,
    log_tx: UnboundedSender<String>,
) {
    let bind_addr = format!("0.0.0.0:{}", port);
    let socket = match UdpSocket::bind(&bind_addr).await {
        Ok(s) => s,
        Err(e) => {
            let _ = log_tx.send(format!("[DNS LỖI] Không thể mở cổng {}: {}", bind_addr, e));
            return;
        }
    };
    let upstream_addr: SocketAddr = match upstream.parse() {
        Ok(addr) => addr,
        Err(e) => {
            let _ = log_tx.send(format!("[DNS LỖI] Upstream không hợp lệ ({}): {}", upstream, e));
            return;
        }
    };

    let _ = log_tx.send(format!(
        "[DNS] Đang lắng nghe tại {} (upstream: {})",
        bind_addr, upstream_addr
    ));

    let mut buf = [0u8; 512];
    loop {
        let Ok((len, client_addr)) = socket.recv_from(&mut buf).await else {
            continue;
        };
        let packet = &buf[..len];

        if let Some((qname, qtype, q_end)) = parse_dns_question(packet) {
            if is_domain_blocked(&qname, level, block_facebook) {
                let resp = build_sinkhole_response(packet, qtype, q_end);
                let _ = socket.send_to(&resp, client_addr).await;
                blocked_counter.fetch_add(1, Ordering::Relaxed);
                let _ = log_tx.send(format!("[DNS BLOCK] {}: {}", client_addr.ip(), qname));
                continue;
            }
        }

        // Forward các domain hợp lệ lên upstream DNS
        if let Ok(fwd) = UdpSocket::bind("0.0.0.0:0").await {
            if fwd.send_to(packet, upstream_addr).await.is_ok() {
                let mut resp_buf = [0u8; 1024];
                if let Ok(Ok((rlen, _))) =
                    timeout(Duration::from_secs(2), fwd.recv_from(&mut resp_buf)).await
                {
                    let _ = socket.send_to(&resp_buf[..rlen], client_addr).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dns_query(domain: &str, qtype: u16) -> Vec<u8> {
        let mut pkt = vec![
            0x12, 0x34, // ID
            0x01, 0x00, // Standard query, RD=1
            0x00, 0x01, // QDCOUNT=1
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        for label in domain.split('.') {
            pkt.push(label.len() as u8);
            pkt.extend_from_slice(label.as_bytes());
        }
        pkt.push(0); // end of QNAME
        pkt.extend_from_slice(&qtype.to_be_bytes());
        pkt.extend_from_slice(&[0x00, 0x01]); // QCLASS IN
        pkt
    }

    #[test]
    fn test_parse_and_sinkhole_dns() {
        let query = sample_dns_query("chatgpt.com", QTYPE_A);
        let (qname, qtype, q_end) = parse_dns_question(&query).expect("Should parse DNS query");
        assert_eq!(qname, "chatgpt.com");
        assert_eq!(qtype, QTYPE_A);

        let resp = build_sinkhole_response(&query, qtype, q_end);
        assert_eq!(&resp[0..2], &[0x12, 0x34]); // Transaction ID preserved
        assert_eq!(resp[7], 1); // ANCOUNT = 1
        assert_eq!(&resp[resp.len() - 4..], &[0, 0, 0, 0]); // 0.0.0.0
    }
}
