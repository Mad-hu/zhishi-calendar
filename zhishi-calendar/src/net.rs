//! 最小 WinHTTP GET 封装：同步、带超时、支持 HTTPS（走系统 TLS / 自动代理）。

use std::ffi::c_void;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpConnect(session: *mut c_void, host: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(
        connect: *mut c_void,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        request: *mut c_void,
        headers: *const u16,
        headers_len: u32,
        optional: *mut c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpReadData(request: *mut c_void, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpQueryHeaders(
        request: *mut c_void,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpSetTimeouts(session: *mut c_void, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
}

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const ERROR_WINHTTP_TIMEOUT: u32 = 12002;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// HTTPS GET，返回响应体字节。错误串直接是可展示给用户的中文提示。
pub fn get_https(host: &str, path: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    unsafe {
        let agent = wide("ZhishiCalendar/1.0");
        let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err("网络异常，未能获取天气".into());
        }
        let r = get_inner(session, host, path, timeout_ms);
        WinHttpCloseHandle(session);
        r
    }
}

unsafe fn get_inner(session: *mut c_void, host: &str, path: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    unsafe {
        WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
        let host_w = wide(host);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() {
            return Err("网络异常，未能获取天气".into());
        }
        let r = (|| -> Result<Vec<u8>, String> {
            let verb = wide("GET");
            let path_w = wide(path);
            let request = WinHttpOpenRequest(
                connect,
                verb.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            if request.is_null() {
                return Err("网络异常，未能获取天气".into());
            }
            let res = (|| -> Result<Vec<u8>, String> {
                if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 {
                    return Err(send_err());
                }
                if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                    return Err(send_err());
                }
                let mut status: u32 = 0;
                let mut len = 4u32;
                WinHttpQueryHeaders(
                    request,
                    WINHTTP_QUERY_FLAG_NUMBER | WINHTTP_QUERY_STATUS_CODE,
                    std::ptr::null(),
                    &mut status as *mut u32 as *mut c_void,
                    &mut len,
                    std::ptr::null_mut(),
                );
                if status != 200 {
                    return Err(format!("HTTP {status}"));
                }
                let mut out = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let mut n: u32 = 0;
                    if WinHttpReadData(request, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n) == 0 {
                        return Err("网络异常，未能获取天气".into());
                    }
                    if n == 0 {
                        break;
                    }
                    out.extend_from_slice(&buf[..n as usize]);
                    if out.len() > 4 * 1024 * 1024 {
                        break;
                    }
                }
                Ok(out)
            })();
            WinHttpCloseHandle(request);
            res
        })();
        WinHttpCloseHandle(connect);
        r
    }
}

fn send_err() -> String {
    let e = unsafe { GetLastError() };
    if e == ERROR_WINHTTP_TIMEOUT {
        "请求超时".into()
    } else {
        "网络异常，未能获取天气".into()
    }
}
