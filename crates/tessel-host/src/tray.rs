//! System tray icon and menu. Runs a Win32 message loop on the calling (main) thread until "Quit"
//! is chosen or [`QuitHandle::quit`] is called; the server runs on its own thread meanwhile.
use std::path::PathBuf;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows::core::HSTRING;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, PeekMessageW, PostThreadMessageW, TranslateMessage, MB_ICONERROR,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MSG, PM_NOREMOVE, WM_QUIT, WM_USER,
};

/// Accent of the default theme (`#7c5cff`).
const ACCENT: [u8; 3] = [0x7c, 0x5c, 0xff];

/// What the tray needs to know.
pub struct TrayConfig {
    /// Loopback settings window (the editor in the browser), e.g. `http://127.0.0.1:7421/settings`.
    pub settings_url: String,
    /// Loopback pair page, e.g. `http://127.0.0.1:7421/pair`.
    pub pair_url: String,
    pub config_dir: PathBuf,
}

/// Ends the tray loop from any thread.
#[derive(Clone, Copy)]
pub struct QuitHandle(u32);

impl QuitHandle {
    /// For the current thread (call on the thread that will run [`run`]). Creates the thread's
    /// message queue now, so a quit posted before the tray is built is not lost.
    pub fn current() -> Self {
        let mut msg = MSG::default();
        let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
        Self(unsafe { GetCurrentThreadId() })
    }

    pub fn quit(&self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, Default::default(), Default::default()) };
    }
}

/// `size`×`size` RGBA tray icon: four rounded tiles in a 2×2 grid, the top-left one in the accent
/// colour (the same mark as the client's favicon), anti-aliased.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32 / 32.0;
    let tiles: [([f32; 2], [u8; 3]); 4] = [
        ([2.0, 2.0], ACCENT),
        ([17.5, 2.0], [0x9a, 0x9a, 0xa8]),
        ([2.0, 17.5], [0x9a, 0x9a, 0xa8]),
        ([17.5, 17.5], [0xc8, 0xc8, 0xd2]),
    ];
    let (side, radius) = (12.5 * s, 3.5 * s);
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            for ([tx, ty], rgb) in tiles {
                // Signed distance to a rounded square; coverage over a one-pixel edge.
                let (cx, cy) = (tx * s + side / 2.0, ty * s + side / 2.0);
                let qx = (px - cx).abs() - (side / 2.0 - radius);
                let qy = (py - cy).abs() - (side / 2.0 - radius);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
                let a = (0.5 - outside).clamp(0.0, 1.0);
                if a > 0.0 {
                    let i = ((y * size + x) * 4) as usize;
                    out[i..i + 3].copy_from_slice(&rgb);
                    out[i + 3] = (a * 255.0).round() as u8;
                }
            }
        }
    }
    out
}

/// Show a message box (blocks the calling thread until dismissed).
pub fn message_box(text: &str, error: bool) {
    let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("Tessel"), MB_OK | icon | MB_SETFOREGROUND) };
}

fn open(target: &str) {
    if let Err(e) = crate::actions::system::open_url(target) {
        tracing::warn!("{e}");
        message_box(&format!("Couldn't open {target}\n\n{e}"), true);
    }
}

fn install_hooks() {
    use crate::install_hooks::{default_hook_exe, default_settings_path, install_and_describe};
    // Off the tray thread: the message box is modal.
    std::thread::spawn(|| {
        let res = default_settings_path().and_then(|s| install_and_describe(&s, &default_hook_exe()?));
        match res {
            Ok(text) => {
                tracing::info!("{text}");
                message_box(&format!("{text}\n\nRestart running Claude Code sessions to pick them up."), false);
            }
            Err(e) => {
                tracing::error!("install hooks: {e:#}");
                message_box(&format!("Couldn't install Claude hooks:\n\n{e:#}"), true);
            }
        }
    });
}

/// Show the tray icon and pump messages on this thread until Quit. `quit` must be the
/// [`QuitHandle::current`] of this thread.
pub fn run(cfg: TrayConfig, quit: QuitHandle) -> anyhow::Result<()> {
    let settings = MenuItem::new("Settings…", true, None);
    let pair = MenuItem::new("Pair a device", true, None);
    let folder = MenuItem::new("Open config folder", true, None);
    let hooks = MenuItem::new("Install Claude hooks", true, None);
    let exit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[&settings, &PredefinedMenuItem::separator(), &pair, &folder, &hooks, &PredefinedMenuItem::separator(), &exit])?;
    let (settings_id, pair_id, folder_id, hooks_id, exit_id) =
        (settings.id().clone(), pair.id().clone(), folder.id().clone(), hooks.id().clone(), exit.id().clone());
    let TrayConfig { settings_url, pair_url, config_dir } = cfg;
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if e.id == settings_id {
            // ShellExecuteW "open": the default browser.
            open(&settings_url);
        } else if e.id == pair_id {
            open(&pair_url);
        } else if e.id == folder_id {
            open(&config_dir.to_string_lossy());
        } else if e.id == hooks_id {
            install_hooks();
        } else if e.id == exit_id {
            quit.quit();
        }
    })));
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Tessel")
        .with_icon(Icon::from_rgba(icon_rgba(32), 32, 32)?)
        .build()?;
    let mut msg = MSG::default();
    loop {
        match unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 {
            0 => break, // WM_QUIT
            -1 => anyhow::bail!("tray message loop failed: {}", windows::core::Error::from_thread()),
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
    MenuEvent::set_event_handler(None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_accent_tile_and_clear_corners() {
        let px = icon_rgba(32);
        assert_eq!(px.len(), 32 * 32 * 4);
        let at = |x: usize, y: usize| &px[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!(at(0, 0)[3], 0, "outside the tiles is transparent");
        assert_eq!(at(16, 16)[3], 0, "gap between tiles");
        assert_eq!(at(8, 8), &[ACCENT[0], ACCENT[1], ACCENT[2], 255], "first tile is the accent");
        assert_eq!(at(24, 24)[3], 255);
        let corner = at(2, 3)[3]; // pixel on the rounded corner is only partly covered
        assert!(corner > 0 && corner < 255, "{corner}");
    }
}
