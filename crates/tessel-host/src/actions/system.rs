//! Launching things and inspecting the foreground window (Win32).
use anyhow::{bail, Context};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SW_SHOWNORMAL};

/// Quote one argument for a Windows command line (CommandLineToArgvW rules).
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in a.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

fn shell_open(target: &str, args: Option<&str>) -> anyhow::Result<()> {
    let target_w = HSTRING::from(target);
    let args_w = args.map(HSTRING::from);
    let args_p = args_w.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr()));
    // ShellExecuteW returns a value > 32 on success.
    let r = unsafe {
        ShellExecuteW(None, windows::core::w!("open"), PCWSTR(target_w.as_ptr()), args_p, PCWSTR::null(), SW_SHOWNORMAL)
    };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        bail!("couldn't open \"{target}\" (ShellExecute code {})", r.0 as usize)
    }
}

pub(super) fn launch(path: &str, args: &[String]) -> anyhow::Result<()> {
    let joined = args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ");
    shell_open(path, (!args.is_empty()).then_some(joined.as_str()))
}

/// Open a URL, file or folder with its default handler.
pub fn open_url(u: &str) -> anyhow::Result<()> {
    shell_open(u, None)
}

fn token_elevated(token: HANDLE) -> anyhow::Result<bool> {
    let mut e = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut e as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    }
    .context("GetTokenInformation")?;
    Ok(e.TokenIsElevated != 0)
}

/// Is the process behind `process` running elevated? Errs only on unexpected failures.
fn process_elevated(process: HANDLE) -> anyhow::Result<bool> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.context("OpenProcessToken")?;
    let r = token_elevated(token);
    let _ = unsafe { CloseHandle(token) };
    r
}

/// PID and image name (`chrome.exe`) of the process that owns the foreground window.
pub(super) fn foreground_process() -> Option<(u32, String)> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    Some((pid, image_name(pid)?))
}

/// Image name (`chrome.exe`) of process `pid`, if we may query it.
fn image_name(pid: u32) -> Option<String> {
    use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32};
    // SAFETY: a handle we open and close here; the buffer outlives the call.
    let proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe { QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len) };
    let _ = unsafe { CloseHandle(proc) };
    r.ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string())
}

/// Bring the topmost visible main window of the process named `app` (`Code.exe`, any case) to the
/// front, restoring it if minimised. False if no such window is open.
pub(super) fn focus_app(app: &str) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindow, GetWindowTextLengthW, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, GW_OWNER, SW_RESTORE,
    };

    struct Find<'a> {
        app: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the `Find` passed to EnumWindows below, alive for the whole call.
        let f = unsafe { &mut *(l.0 as *mut Find) };
        let main = unsafe { IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 }
            && unsafe { GetWindow(h, GW_OWNER) }.map_or(true, |o| o.0.is_null());
        if main {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if image_name(pid).is_some_and(|n| n.eq_ignore_ascii_case(f.app)) {
                f.found = Some(h);
                return false.into(); // top of the z-order comes first: take the first match
            }
        }
        true.into()
    }
    let mut find = Find { app, found: None };
    // EnumWindows reports an error when the callback stops early; the answer is in `find`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut find as *mut Find as isize)) };
    let Some(h) = find.found else { return false };

    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        // Windows only lets the app with the last input take the foreground. Borrow the current
        // foreground thread's input state; if that isn't enough, send a bare Alt tap (the usual unlock).
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = BringWindowToTop(h);
        let mut ok = SetForegroundWindow(h).as_bool();
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        if !ok {
            let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, dwFlags: flags, ..Default::default() } },
            };
            SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
            ok = SetForegroundWindow(h).as_bool();
        }
        ok || GetForegroundWindow() == h
    }
}

/// True if the foreground window's process is elevated and we are not, so SendInput would be
/// dropped by UIPI. Unknown cases (no foreground window, can't open the process) count as false.
pub(super) fn foreground_elevated() -> bool {
    // If we are elevated ourselves, UIPI doesn't block us.
    if process_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false) {
        return false;
    }
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let Ok(proc) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let r = process_elevated(proc);
    let _ = unsafe { CloseHandle(proc) };
    match r {
        Ok(v) => v,
        // A higher-integrity process refuses to hand its token to a normal user.
        Err(e) => e
            .downcast_ref::<windows::core::Error>()
            .is_some_and(|w| w.code() == ERROR_ACCESS_DENIED.to_hresult()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_like_windows_expects() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(quote_arg("C:\\dir with\\"), "\"C:\\dir with\\\\\"");
    }
}

#[cfg(test)]
mod smoke {
    #[test]
    fn foreground_check_does_not_panic() {
        let _ = super::foreground_elevated(); // read-only query, safe to run anywhere
    }
}
