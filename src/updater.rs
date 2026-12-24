use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub download_url: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate {
        current: String,
    },
    Available(UpdateManifest),
    Downloading {
        version: String,
        downloaded: u64,
        total: u64,
    },
    Verifying {
        version: String,
    },
    Installing {
        version: String,
    },
    Ready(String),
    Error(String),
}

pub fn cache_bust_url(url: &str) -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if url.contains('?') {
        format!("{url}&t={ts}")
    } else {
        format!("{url}?t={ts}")
    }
}

/// (major, minor, patch, pre-release). Finished versions sort after their pre-releases.
pub fn parse_semver(v: &str) -> Option<(u32, u32, u32, u32)> {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let clean = clean.split('+').next()?;
    let (core, pre) = match clean.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (clean, None),
    };
    let mut parts = core.split('.');
    let maj = parts.next()?.parse().ok()?;
    let min = parts.next().unwrap_or("0").parse().ok()?;
    let pat = parts.next().unwrap_or("0").parse().ok()?;
    let pre = match pre {
        // "beta.2" -> 2
        Some(p) => p.rsplit('.').next().and_then(|n| n.parse().ok()).unwrap_or(0),
        None => u32::MAX,
    };
    Some((maj, min, pat, pre))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// The manifest may only point at files from the place it came from:
/// the same host, and on GitHub also the same owner and repository.
pub fn same_source(manifest_url: &str, download_url: &str) -> bool {
    fn origin(url: &str) -> Option<Vec<String>> {
        let rest = url.trim().strip_prefix("https://")?;
        let mut parts = rest.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        if host.is_empty() || host.contains('@') {
            return None;
        }
        let depth = if host == "github.com" { 2 } else { 0 };
        let mut out = vec![host];
        for _ in 0..depth {
            out.push(parts.next().filter(|p| !p.is_empty() && *p != "..")?.to_ascii_lowercase());
        }
        (!url.contains("/../")).then_some(out)
    }
    matches!((origin(manifest_url), origin(download_url)), (Some(a), Some(b)) if a == b)
}

pub fn validate_https_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("Chỉ cho phép tải cập nhật qua kết nối HTTPS bảo mật.".to_string());
    }
    if trimmed.len() <= 10 || trimmed.contains(' ') {
        return Err("URL cập nhật không hợp lệ.".to_string());
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Mã băm SHA-256 trong manifest không hợp lệ.".to_string());
    }
    let actual = sha256_hex(bytes);
    if actual != expected {
        return Err(format!("Mã băm SHA-256 không khớp (nhận {}…)", &actual[..8]));
    }
    Ok(())
}

pub fn atomic_replace_with_rollback(target_exe: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let dir = target_exe
        .parent()
        .ok_or_else(|| "Đường dẫn tệp đích không hợp lệ.".to_string())?;
    let file_name = target_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("taskbar-cat.exe");
    let new_path = dir.join(format!("{file_name}.new"));
    let bak_path = dir.join(format!("{file_name}.bak"));

    fs::write(&new_path, new_bytes).map_err(|e| format!("Không thể ghi file tạm: {e}"))?;
    let had_old = target_exe.exists();
    if had_old {
        let _ = fs::remove_file(&bak_path);
        fs::rename(target_exe, &bak_path).map_err(|e| {
            let _ = fs::remove_file(&new_path);
            format!("Không thể sao lưu bản cũ: {e}")
        })?;
    }
    if let Err(e) = fs::rename(&new_path, target_exe) {
        if had_old && bak_path.exists() {
            let _ = fs::rename(&bak_path, target_exe);
        }
        let _ = fs::remove_file(&new_path);
        return Err(format!("Hoán đổi thất bại, đã hoàn tác bản cũ: {e}"));
    }
    Ok(())
}

use std::sync::{Arc, Mutex};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_UPDATE_RESTART: u32 = WM_APP + 20;

/// How long a new version must keep running before the old one is thrown away.
pub const HEALTHY_AFTER_SECS: u32 = 20;
const WATCH_SECS: u64 = 12;

fn sibling(exe: &Path, suffix: &str) -> std::path::PathBuf {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("taskbar-cat.exe");
    exe.with_file_name(format!("{name}.{suffix}"))
}

/// Called once this version has proven that it runs.
pub fn discard_backup() {
    if let Ok(exe) = std::env::current_exe() {
        for suffix in ["bak", "old", "bad"] {
            let _ = fs::remove_file(sibling(&exe, suffix));
        }
    }
}

/// Puts the previous executable back in place. The broken one is kept as `.bad`.
pub fn restore_backup(exe: &Path) -> std::io::Result<()> {
    let bak = sibling(exe, "bak");
    if !bak.exists() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let bad = sibling(exe, "bad");
    let _ = fs::remove_file(&bad);
    fs::rename(exe, &bad)?;
    fs::rename(&bak, exe)
}

#[cfg(windows)]
fn spawn_detached(exe_path: &Path) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::process::Command::new(exe_path)
        .arg("--updated")
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
}

/// Starts the updated executable and stays around for a few seconds (without any window).
/// If it cannot start or crashes, the previous version is restored and started instead.
#[cfg(windows)]
pub fn launch_and_watch(exe: &Path) {
    let healthy = match spawn_detached(exe) {
        Err(_) => false,
        Ok(mut child) => {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(WATCH_SECS);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                    _ => break true,
                }
            }
        }
    };
    if !healthy && restore_backup(exe).is_ok() {
        let _ = spawn_detached(exe);
    }
}

#[cfg(windows)]
pub fn spawn_check_flow(
    manifest_url: String,
    current_version: String,
    shared: Arc<Mutex<UpdateState>>,
) {
    std::thread::spawn(move || {
        let set = |st: UpdateState| {
            if let Ok(mut g) = shared.lock() {
                *g = st;
            }
        };
        set(UpdateState::Checking);
        let url = cache_bust_url(&manifest_url);
        let bytes = match fetch_https_bytes(&url) {
            Ok(b) => b,
            Err(e) => {
                set(UpdateState::Error(e));
                return;
            }
        };
        let clean = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
        let manifest: UpdateManifest = match serde_json::from_slice(clean) {
            Ok(m) => m,
            Err(e) => {
                set(UpdateState::Error(format!("Manifest không hợp lệ: {e}")));
                return;
            }
        };
        if let Err(e) = validate_https_url(&manifest.download_url) {
            set(UpdateState::Error(e));
            return;
        }
        if !same_source(&manifest_url, &manifest.download_url) {
            set(UpdateState::Error("Bản cập nhật trỏ tới nguồn lạ nên đã bị từ chối.".to_string()));
            return;
        }
        if !is_newer_version(&current_version, &manifest.version) {
            set(UpdateState::UpToDate { current: current_version });
            return;
        }
        set(UpdateState::Available(manifest));
    });
}

#[cfg(windows)]
pub fn spawn_download_flow(
    manifest: UpdateManifest,
    shared: Arc<Mutex<UpdateState>>,
    notify_hwnd_raw: isize,
) {
    std::thread::spawn(move || {
        let set = |st: UpdateState| {
            if let Ok(mut g) = shared.lock() {
                *g = st;
            }
        };
        if let Err(e) = validate_https_url(&manifest.download_url) {
            set(UpdateState::Error(e));
            return;
        }
        let ver = manifest.version.clone();
        set(UpdateState::Downloading { version: ver.clone(), downloaded: 0, total: 0 });
        let shared_prog = Arc::clone(&shared);
        let ver_prog = ver.clone();
        let exe_bytes = match fetch_https_bytes_with_progress(&manifest.download_url, move |dl, tot| {
            if let Ok(mut g) = shared_prog.lock() {
                *g = UpdateState::Downloading {
                    version: ver_prog.clone(),
                    downloaded: dl,
                    total: tot,
                };
            }
        }) {
            Ok(b) => b,
            Err(e) => {
                set(UpdateState::Error(e));
                return;
            }
        };
        set(UpdateState::Verifying { version: ver.clone() });
        if let Err(e) = verify_sha256(&exe_bytes, &manifest.sha256) {
            set(UpdateState::Error(e));
            return;
        }
        set(UpdateState::Installing { version: ver.clone() });
        let Ok(cur_exe) = std::env::current_exe() else {
            set(UpdateState::Error("Không xác định được đường dẫn .exe hiện tại.".to_string()));
            return;
        };
        if let Err(e) = atomic_replace_with_rollback(&cur_exe, &exe_bytes) {
            set(UpdateState::Error(e));
            return;
        }
        set(UpdateState::Ready(ver));
        // Brief pause so the user sees the 100% completion state before smooth relaunch.
        std::thread::sleep(std::time::Duration::from_millis(450));
        // Main thread performs clean shutdown, releases mutex, then spawns detached updated exe.
        if notify_hwnd_raw != 0 {
            unsafe {
                let hwnd = windows::Win32::Foundation::HWND(notify_hwnd_raw as *mut core::ffi::c_void);
                let _ = PostMessageW(
                    hwnd,
                    WM_UPDATE_RESTART,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
    });
}

#[cfg(windows)]
pub fn fetch_https_bytes(url: &str) -> Result<Vec<u8>, String> {
    fetch_https_bytes_with_progress(url, |_, _| {})
}

#[cfg(windows)]
pub fn fetch_https_bytes_with_progress<F: FnMut(u64, u64)>(
    url: &str,
    mut on_progress: F,
) -> Result<Vec<u8>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    validate_https_url(url)?;
    let rest = &url["https://".len()..];
    let (host_port, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match host_port.find(':') {
        Some(i) => (
            &host_port[..i],
            host_port[i + 1..].parse::<u16>().map_err(|_| "Cổng HTTPS không hợp lệ.")?,
        ),
        None => (host_port, 443u16),
    };

    let to_w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let agent = to_w("TaskbarCat/1.0");
    let whost = to_w(host);
    let wpath = to_w(path);
    let verb = to_w("GET");
    let headers = to_w("Cache-Control: no-cache\r\nPragma: no-cache\r\n");

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("Không khởi tạo được WinHTTP.".to_string());
        }
        let conn = WinHttpConnect(session, PCWSTR(whost.as_ptr()), port, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("Không kết nối được máy chủ cập nhật.".to_string());
        }
        let req = WinHttpOpenRequest(
            conn,
            PCWSTR(verb.as_ptr()),
            PCWSTR(wpath.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return Err("Không tạo được yêu cầu HTTPS.".to_string());
        }
        let ok = WinHttpSendRequest(req, Some(&headers[..headers.len() - 1]), None, 0, 0, 0).is_ok()
            && WinHttpReceiveResponse(req, std::ptr::null_mut()).is_ok();
        let mut out = Vec::new();
        let mut err = None;
        let mut total_bytes: u64 = 0;
        if !ok {
            err = Some("Không thể tải dữ liệu cập nhật (HTTPS).".to_string());
        } else {
            let mut status = 0u32;
            let mut slen = std::mem::size_of::<u32>() as u32;
            let qok = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut _),
                &mut slen,
                std::ptr::null_mut(),
            )
            .is_ok();
            if qok && status != 200 {
                err = Some(format!("Máy chủ cập nhật trả về HTTP {status}."));
            } else {
                let mut cl_buf = [0u16; 32];
                let mut cl_len = (cl_buf.len() * 2) as u32;
                if WinHttpQueryHeaders(
                    req,
                    WINHTTP_QUERY_CONTENT_LENGTH,
                    PCWSTR::null(),
                    Some(cl_buf.as_mut_ptr() as *mut _),
                    &mut cl_len,
                    std::ptr::null_mut(),
                )
                .is_ok()
                {
                    let n = (cl_len as usize) / 2;
                    let s = String::from_utf16_lossy(&cl_buf[..n.min(cl_buf.len())]);
                    total_bytes = s.trim().trim_end_matches('\0').parse::<u64>().unwrap_or(0);
                }
            }
        }
        if err.is_none() {
            let mut last_reported: u64 = 0;
            on_progress(0, total_bytes);
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(req, &mut avail).is_err() {
                    err = Some("Lỗi đọc luồng dữ liệu HTTPS.".to_string());
                    break;
                }
                if avail == 0 {
                    break;
                }
                let mut buf = vec![0u8; avail as usize];
                let mut read = 0u32;
                if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, avail, &mut read).is_err() {
                    err = Some("Lỗi đọc gói dữ liệu HTTPS.".to_string());
                    break;
                }
                buf.truncate(read as usize);
                out.extend_from_slice(&buf);
                let cur = out.len() as u64;
                if cur.saturating_sub(last_reported) >= 32 * 1024 || (total_bytes > 0 && cur >= total_bytes) {
                    last_reported = cur;
                    on_progress(cur, total_bytes);
                }
                if out.len() > 32 * 1024 * 1024 {
                    err = Some("Tệp cập nhật vượt quá giới hạn an toàn (32 MB).".to_string());
                    break;
                }
            }
            if err.is_none() {
                let final_len = out.len() as u64;
                on_progress(final_len, total_bytes.max(final_len));
            }
        }
        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        if let Some(e) = err {
            Err(e)
        } else {
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("v1.0.0", "v1.1.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
    }

    #[test]
    fn prerelease_ordering() {
        assert!(is_newer_version("1.0.8", "1.1.0-beta.1"));
        assert!(is_newer_version("1.1.0-beta.1", "1.1.0-beta.2"));
        assert!(is_newer_version("1.1.0-beta.2", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0-beta.9"));
    }

    #[test]
    fn download_must_come_from_the_same_repo() {
        let m = "https://github.com/bangnguyen152/taskbar-cat/releases/latest/download/manifest.json";
        assert!(same_source(m, "https://github.com/bangnguyen152/taskbar-cat/releases/download/v2/taskbar-cat.exe"));
        for bad in [
            "https://github.com/evil/taskbar-cat/releases/download/v2/taskbar-cat.exe",
            "https://github.com.evil.io/bangnguyen152/taskbar-cat/a.exe",
            "https://github.com@evil.io/bangnguyen152/taskbar-cat/a.exe",
            "https://github.com/bangnguyen152/taskbar-cat/../../evil/x/a.exe",
            "http://github.com/bangnguyen152/taskbar-cat/a.exe",
        ] {
            assert!(!same_source(m, bad), "{bad}");
        }
    }

    #[test]
    fn broken_update_is_rolled_back() {
        let dir = std::env::temp_dir().join("taskbar_cat_rollback_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("taskbar-cat.exe");
        fs::write(&exe, b"old").unwrap();
        atomic_replace_with_rollback(&exe, b"broken").unwrap();
        restore_backup(&exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert_eq!(fs::read(dir.join("taskbar-cat.exe.bad")).unwrap(), b"broken");
        assert!(restore_backup(&exe).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_that_cannot_start_brings_old_version_back() {
        let dir = std::env::temp_dir().join("taskbar_cat_watch_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("taskbar-cat.exe");
        // A harmless system tool stands in for the working old version.
        let old = fs::read(r"C:\Windows\System32\hostname.exe").unwrap();
        fs::write(&exe, &old).unwrap();
        atomic_replace_with_rollback(&exe, b"not a program").unwrap();
        launch_and_watch(&exe);
        assert_eq!(fs::read(&exe).unwrap(), old);
        std::thread::sleep(std::time::Duration::from_millis(500));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_non_https_urls() {
        assert!(validate_https_url("http://example.com/app.exe").is_err());
        assert!(validate_https_url("file:///c:/app.exe").is_err());
        assert!(validate_https_url("https://github.com/user/taskbar-cat/releases/latest/download/manifest.json").is_ok());
    }

    #[test]
    fn sha256_verify_and_reject_tampered() {
        let data = b"taskbar-cat-binary-v1.1.0";
        let good = sha256_hex(data);
        assert!(verify_sha256(data, &good).is_ok());
        assert!(verify_sha256(b"tampered!", &good).is_err());
        assert!(verify_sha256(data, "not-a-hash").is_err());
    }

    #[test]
    fn atomic_replace_swaps_and_preserves_backup() {
        let dir = std::env::temp_dir().join("taskbar_cat_upd_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("taskbar-cat.exe");
        fs::write(&target, b"old-version").unwrap();

        atomic_replace_with_rollback(&target, b"new-version").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-version");
        assert_eq!(fs::read(dir.join("taskbar-cat.exe.bak")).unwrap(), b"old-version");
        assert!(!dir.join("taskbar-cat.exe.new").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_manifest_with_utf8_bom() {
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice(br#"{"version":"1.0.2","download_url":"https://example.com/a.exe","sha256":"0000000000000000000000000000000000000000000000000000000000000000"}"#);
        let clean = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let m: UpdateManifest = serde_json::from_slice(clean).unwrap();
        assert_eq!(m.version, "1.0.2");
    }
}
