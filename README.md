# ZeroAI (`zero-ai`)

**ZeroAI** là một daemon chạy ngầm viết bằng **Rust** giúp bạn "cai AI" bằng cách khống chế hệ thống ở **tầng mạng** (`hosts` file + DNS Sinkhole) và **tầng tiến trình** (tự động dừng các LLM chạy local), kết hợp **sổ cái điểm thưởng (XP)** ký mã hóa **SHA-256** chống gian lận.

---

## Mục lục

1. [Các cấp độ khống chế (Strictness Tiers)](#1-các-cấp-độ-khống-chế-strictness-tiers)
2. [Hệ thống XP, Cấp bậc & Chống gian lận](#2-hệ-thống-xp-cấp-bậc--chống-gian-lận)
3. [Cài đặt & Biên dịch từ mã nguồn](#3-cài-đặt--biên-dịch-từ-mã-nguồn)
4. [Hướng dẫn sử dụng chi tiết (Windows / Linux / macOS)](#4-hướng-dẫn-sử-dụng-chi-tiết)
5. [Chặn AI trên điện thoại (iOS & Android) qua DNS Sinkhole](#5-chặn-ai-trên-điện-thoại-qua-dns-sinkhole)
6. [Lưu ý quan trọng: Tắt DNS-over-HTTPS (DoH) trên trình duyệt](#6-tắt-dns-over-https-doh-trên-trình-duyệt)
7. [Cấu trúc mã nguồn](#7-cấu-trúc-mã-nguồn)
8. [Xử lý sự cố thường gặp (Troubleshooting)](#8-xử-lý-sự-cố-thường-gặp)

---

## 1. Các cấp độ khống chế (Strictness Tiers)

| Cấp độ | Phạm vi khống chế | Cơ chế bảo vệ | Hệ số thưởng |
| --- | --- | --- | --- |
| **Level 1 (Soft)** | Chặn Web UI AI phổ biến | Cho phép dừng giữa chừng bằng `stop` hoặc `Ctrl+C` (mất XP phiên đó) | **1.0x XP / phút** |
| **Level 2 (Strict)** | Web UI + AI API endpoints + Tự động kill Local LLM | Watchdog kiểm tra & ghi đè lại file `hosts` mỗi **3 giây** nếu bị sửa tay | **2.5x XP / phút** |
| **Level 2.5 (Locked)** | Giống **Level 2** (chưa chặn mirror/IDE như Level 3) | **Khóa cứng thời gian**: Từ chối lệnh `stop` và chặn `Ctrl+C` đến khi hết giờ | **3.5x XP / phút** |
| **Level 2.5\* (Multi-Day)** | Giống **Level 2** nhưng khóa theo **số ngày** (`--days`) | **Khóa cứng + Reboot Guard**: Cấm `stop`/`Ctrl+C` và tự chạy tiếp khi tắt máy bật lại (Windows Task Scheduler) | **4.0x XP / phút** |
| **Level 3 (Ironclad)** | Toàn bộ Level 2 + Mirror / Wrapper / Coding AI | **Khóa cứng thời gian**: Từ chối lệnh `stop` và chặn `Ctrl+C` cho đến khi hết giờ | **5.0x XP / phút** |

### Danh sách domain & tiến trình bị chặn

- **Level 1 (Web UI):** `chatgpt.com`, `chat.openai.com`, `claude.ai`, `gemini.google.com`, `aistudio.google.com`, `perplexity.ai`, `www.perplexity.ai`, `poe.com`, `deepseek.com`, `www.deepseek.com`, `chat.deepseek.com`, `copilot.microsoft.com`, `grok.com`, `chat.qwen.ai`, `mistral.ai`, `chat.mistral.ai`, `google.com`, `www.google.com`, `notebook.google.com`, `notebooklm.google.com` *(chỉ chặn đúng domain Google liệt kê, các dịch vụ khác như `mail.google.com`, `drive.google.com`, `docs.google.com` không bị chặn)*
- **Level 2 (+ API & Local LLM):**
  - Domain API: `api.openai.com`, `api.anthropic.com`, `generativelanguage.googleapis.com`, `api.deepseek.com`, `api.together.xyz`, `api.groq.com`, `openrouter.ai`
  - Tiến trình Local LLM bị kill tự động: `ollama`, `lmstudio`, `llama-server`, `jan`, `koboldcpp`
- **Level 3 (+ Mirror/Wrapper/IDE):** `huggingface.co`, `character.ai`, `you.com`, `phind.com`, `v0.dev`, `bolt.new`, `cursor.sh`

---

## 2. Hệ thống XP, Cấp bậc & Chống gian lận

### Công thức tính điểm
$$\text{XP nhận được} = \text{Số phút hoàn thành} \times \text{Hệ số Level}$$

Ví dụ:
- 60 phút Level 1 = `60 XP`
- 60 phút Level 2 = `150 XP`
- 90 phút Level 3 = `450 XP`

> **Lưu ý:** Chỉ khi đồng hồ đếm ngược kết thúc tự nhiên bạn mới được cộng XP. Nếu hủy sớm (ở Level 1–2) hoặc tắt cưỡng bức, phiên đó sẽ **0 XP**.

### Hệ thống cấp bậc
- `0 – 499 XP`: **Hạng Đồng** — *Prompt Dependent (Còn lệ thuộc AI)*
- `500 – 1999 XP`: **Hạng Bạc** — *Syntax Survivor (Tự lực cánh sinh)*
- `2000 – 4999 XP`: **Hạng Vàng** — *Raw Brainpower (Não bộ thuần khiết)*
- `>= 5000 XP`: **Hạng Kim Cương** — *Pure Human Sovereign (Bậc thầy độc lập)*

### Sổ cái chống gian lận (`zero_ai_ledger.json`)
- File sổ cái được lưu tại thư mục tạm của hệ thống (`%TEMP%\zero_ai_ledger.json` trên Windows, `/tmp/zero_ai_ledger.json` trên Linux/macOS).
- Mỗi lần lưu, toàn bộ trạng thái (`total_xp`, `total_clean_minutes`, `active_session`, `redeemed_history`) được băm **SHA-256** kèm salt bí mật.
- Nếu phát hiện file bị chỉnh sửa thủ công sai chữ ký, ZeroAI sẽ tự động **reset `total_xp` và `total_clean_minutes` về `0`**.

---

## 3. Cài đặt & Biên dịch từ mã nguồn

### Bước 1: Cài đặt Rust
Nếu máy chưa có Rust:
- **Windows:** Tải và chạy `rustup-init.exe` từ [rustup.rs](https://rustup.rs). Nếu không cài Visual Studio C++ Build Tools, chọn toolchain GNU (`rustup default stable-x86_64-pc-windows-gnu`).
- **Linux / macOS:**
  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

### Bước 2: Biên dịch và chạy kiểm thử
```powershell
# Chạy unit test (7 test)
cargo test

# Biên dịch bản tối ưu (Release)
cargo build --release
```

File thực thi sau khi biên dịch nằm tại:
- Windows: `target\release\zero-ai.exe`
- Linux / macOS: `target/release/zero-ai`

---

## 4. Hướng dẫn sử dụng chi tiết

> **Quan trọng:** Vì ZeroAI cần ghi file `hosts` hệ thống (`C:\Windows\System32\drivers\etc\hosts` hoặc `/etc/hosts`) và dừng tiến trình, bạn **bắt buộc** phải chạy lệnh `start` và `stop` với quyền **Administrator** (Windows) hoặc **`sudo`** (Linux/macOS).

### Trên Windows (PowerShell quyền Administrator)

1. Nhấn `Win + X` -> chọn **Terminal (Admin)** hoặc **Windows PowerShell (Admin)**.
2. Di chuyển vào thư mục dự án (vì cửa sổ Admin mặc định mở ở `C:\Windows\system32`):
   ```powershell
   cd C:\AntiAI
   ```
3. **Chế độ Menu tương tác (khuyên dùng — dễ nhất):**
   Chỉ cần chạy không tham số (hoặc chuột phải `zero-ai.exe` -> *Run as administrator*):
   ```powershell
   .\target\release\zero-ai.exe
   ```
   Menu sẽ hiển thị sẵn **Hồ sơ XP + Thanh tiến độ lên hạng**, cho phép bạn chọn phím `[1]–[4]` để bắt đầu phiên, xem danh sách domain chặn, đổi thưởng hoặc dừng phiên mà không cần nhớ lệnh.
4. **Hoặc chạy nhanh bằng dòng lệnh (CLI):**
   ```powershell
   # Level 2 (mặc định) trong 60 phút
   .\target\release\zero-ai.exe start

   # Level 3 (Ironclad - khóa cứng) trong 90 phút (hiển thị Live Dashboard đếm ngược từng giây)
   .\target\release\zero-ai.exe start --level 3 --minutes 90

   # Khóa cứng dài ngày (Level 2.5*): khóa 7 ngày, tắt máy bật lại vẫn tự chạy tiếp
   .\target\release\zero-ai.exe start --level 2.5* --days 7

   # Khóa kèm chặn thêm facebook.com (tùy chọn --facebook)
   .\target\release\zero-ai.exe start --level 2 --minutes 60 --facebook

   # Level 1 (Soft) trong 30 phút
   .\target\release\zero-ai.exe start -l 1 -m 30
   ```
4. Mở **một cửa sổ Terminal khác** (không cần quyền Admin) để kiểm tra tiến độ, xem XP hoặc đổi thưởng trong lúc đang chạy:
   ```powershell
   cd C:\AntiAI

   # Xem trạng thái, thời gian còn lại, cấp bậc và tổng XP
   .\target\release\zero-ai.exe status

   # Đổi điểm XP lấy phần thưởng tự thiết lập
   .\target\release\zero-ai.exe redeem 300 "1 ly Matcha Latte"
   .\target\release\zero-ai.exe redeem 150 "30 phut choi game"
   ```
5. Dừng phiên sớm (chỉ có tác dụng ở **Level 1** và **Level 2**):
   ```powershell
   .\target\release\zero-ai.exe stop
   ```
   Nếu đang ở **Level 3** và chưa hết giờ, lệnh `stop` và tổ hợp `Ctrl+C` đều bị từ chối.

### Trên Linux / macOS
```bash
# Bắt đầu phiên Level 3 trong 90 phút
sudo ./target/release/zero-ai start --level 3 --minutes 90

# Terminal khác: xem trạng thái & đổi thưởng
./target/release/zero-ai status
./target/release/zero-ai redeem 300 "1 ly Matcha Latte"
```

---

## 5. Chặn AI trên điện thoại qua DNS Sinkhole

Hệ điều hành iOS/Android không cho phép app thường sửa `/etc/hosts`, nên ZeroAI tích hợp sẵn một **DNS Sinkhole Server** (UDP cổng 53).

### Bước 1: Chạy ZeroAI kèm `--dns` trên PC
```powershell
# Mở bằng PowerShell Admin
cd C:\AntiAI
.\target\release\zero-ai.exe start --level 3 --minutes 90 --dns
```
Tuỳ chọn nâng cao:
- `--dns-port 53`: Đổi cổng lắng nghe nếu cần (mặc định `53`).
- `--dns-upstream 1.1.1.1:53`: Đổi DNS chuyển tiếp cho các trang web bình thường (mặc định Cloudflare `1.1.1.1:53`, có thể đổi sang `8.8.8.8:53`).

### Bước 2: Mở Firewall trên Windows cho cổng UDP 53 (chỉ cần làm 1 lần)
```powershell
New-NetFirewallRule -DisplayName "ZeroAI DNS Sinkhole" -Direction Inbound -Protocol UDP -LocalPort 53 -Action Allow
```

### Bước 3: Xem IP LAN của PC
Chạy `ipconfig` trên PC, tìm dòng **IPv4 Address** (ví dụ: `192.168.1.15`).

### Bước 4: Trỏ DNS trên điện thoại (chung mạng Wi-Fi)
- **iPhone (iOS):** `Cài đặt` -> `Wi-Fi` -> bấm chữ `(i)` cạnh tên Wi-Fi -> `Định cấu hình DNS` -> chọn **Thủ công** -> xóa DNS cũ và thêm IP của PC (`192.168.1.15`) -> `Lưu`.
- **Android:** `Cài đặt` -> `Mạng & Internet` -> `Wi-Fi` -> chạm giữ hoặc bấm bánh răng ở Wi-Fi đang kết nối -> `Sửa đổi mạng` -> `Tùy chọn nâng cao` -> Cài đặt IP chọn **Tĩnh (Static)** -> nhập `DNS 1` là IP của PC (`192.168.1.15`).

---

## 6. Tắt DNS-over-HTTPS (DoH) trên trình duyệt

Một số trình duyệt hiện đại tự bật **DNS-over-HTTPS (Secure DNS)**, khiến trình duyệt bỏ qua file `hosts` của Windows và vẫn truy cập được trang AI. Để chặn triệt để:

- **Google Chrome:** `Settings` -> `Privacy and security` -> `Security` -> tắt **Use secure DNS** (hoặc chọn `With your current service provider`).
- **Microsoft Edge:** `Settings` -> `Privacy, search, and services` -> kéo xuống phần `Security` -> tắt **Use secure DNS to specify how to lookup the network address for websites**.
- **Mozilla Firefox:** `Settings` -> `Privacy & Security` -> kéo xuống `DNS over HTTPS` -> chọn **Off**.

---

## 7. Cấu trúc mã nguồn

- [`Cargo.toml`](Cargo.toml): Khai báo dependencies.
- [`src/main.rs`](src/main.rs): CLI (`clap`) xử lý `start`, `stop`, `status`, `redeem`.
- [`src/ledger.rs`](src/ledger.rs): Sổ cái XP, ký/xác thực SHA-256, xếp hạng và đổi thưởng.
- [`src/blocker.rs`](src/blocker.rs): Danh sách domain theo Level, cập nhật/khôi phục file `hosts` an toàn, kill tiến trình Local LLM.
- [`src/watchdog.rs`](src/watchdog.rs): Vòng lặp daemon 3 giây, đếm ngược, cộng XP và khóa `Ctrl+C` ở Level 3.
- [`src/dns.rs`](src/dns.rs): DNS Sinkhole async bằng `tokio::net::UdpSocket`.

---

## 8. Xử lý sự cố thường gặp

- **Lỗi `.\target\release\zero-ai.exe : The term ... is not recognized`**
  - Nguyên nhân: PowerShell Admin mở mặc định ở `C:\Windows\system32`.
  - Cách sửa: Chạy `cd C:\AntiAI` trước khi chạy lệnh.
- **Lỗi `[LỖI QUYỀN TRUY CẬP] Hãy chạy chương trình với quyền Administrator/sudo`**
  - Nguyên nhân: Chưa mở Terminal bằng quyền Admin.
  - Cách sửa: Mở lại Terminal bằng **Run as Administrator** (Windows) hoặc thêm `sudo` (Linux/macOS).
- **Lỗi `[DNS SINKHOLE] Không thể mở cổng 0.0.0.0:53`**
  - Nguyên nhân: Đã có dịch vụ khác chiếm cổng 53 (ví dụ: ICS / Docker / DNS client cục bộ).
  - Cách sửa: Kiểm tra bằng `netstat -ano | findstr :53` hoặc chạy với cổng khác qua `--dns-port 5353`.
- **Thoát bất thường giữa chừng khiến file `hosts` vẫn còn dòng chặn**
  - Cách sửa: Chạy lệnh `.\target\release\zero-ai.exe stop` (với quyền Admin) để tự động dọn sạch đoạn `# >>> ZERO-AI-BLOCK-START ... # <<< ZERO-AI-BLOCK-END` mà không ảnh hưởng các cấu hình khác trong `hosts`.
