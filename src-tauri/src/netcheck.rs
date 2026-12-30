//! Minimal HTTP(S) text fetch for update manifests.
//!
//! Uses WinHTTP instead of the webview so the check works with any static
//! host regardless of CORS headers (and keeps the dependency list empty).

use core::ffi::c_void;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn split_url(url: &str) -> Option<(bool, String, u16, String)> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if hostport.is_empty() || hostport.len() > 255 {
        return None;
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h.to_string(), p.parse::<u16>().ok()?)
        }
        _ => (hostport.to_string(), if secure { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }
    Some((secure, host, port, path))
}

/// Fetch a small text document (manifest). Errors are user-readable Chinese.
pub fn fetch_text(url: &str, max_bytes: usize) -> Result<String, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let (secure, host, port, path) = split_url(url).ok_or("仅支持 http(s) 地址")?;
    let max_bytes = max_bytes.clamp(1024, 256 * 1024);
    let agent = wide("MonitorBar/update-check");
    let hostw = wide(&host);
    let pathw = wide(&path);
    let verb = wide("GET");
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("网络会话创建失败".into());
        }
        WinHttpSetTimeouts(session, 4000, 5000, 5000, 10000);
        let connect = WinHttpConnect(session, hostw.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("无法连接更新服务器".into());
        }
        let req = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            pathw.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { 0 },
        );
        if req.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("请求创建失败".into());
        }

        let mut result = Err("更新服务器无响应".to_string());
        let sent = WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0;
        if sent {
            let mut status: u32 = 0;
            let mut len: u32 = 4;
            let ok = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut len,
                std::ptr::null_mut(),
            ) != 0;
            if !ok {
                result = Err("读取响应状态失败".into());
            } else if status != 200 {
                result = Err(format!("更新服务器返回 HTTP {}", status));
            } else {
                let mut text: Vec<u8> = Vec::new();
                loop {
                    if text.len() >= max_bytes {
                        break;
                    }
                    let mut avail: u32 = 0;
                    if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 {
                        break;
                    }
                    let take = avail.min((max_bytes - text.len()) as u32).max(1);
                    let mut chunk = vec![0u8; take as usize];
                    let mut read: u32 = 0;
                    if WinHttpReadData(req, chunk.as_mut_ptr() as *mut c_void, take, &mut read) == 0
                        || read == 0
                    {
                        break;
                    }
                    text.extend_from_slice(&chunk[..read as usize]);
                }
                result = String::from_utf8(text).map_err(|_| "更新清单不是 UTF-8".to_string());
            }
        }

        WinHttpCloseHandle(req);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        result
    }
}
