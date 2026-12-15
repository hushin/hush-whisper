use anyhow::{anyhow, Result};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::thread;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11,
    VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_INSERT, VK_LEFT,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW,
    RegisterClassExW, TranslateMessage, HWND_MESSAGE, MSG, WM_APP, WM_HOTKEY, WM_QUIT, WNDCLASSEXW,
};

const HOTKEY_ID: i32 = 0x5748; // "WH"
const WM_REBIND_HOTKEY: u32 = WM_APP + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedShortcut {
    pub modifiers: u32,
    pub vk: u32,
}

pub fn parse_shortcut(input: &str) -> Result<ParsedShortcut> {
    let mut modifiers: u32 = MOD_NOREPEAT.0;
    let mut key_vk: Option<u32> = None;

    for raw in input.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let upper = token.to_ascii_uppercase();
        match upper.as_str() {
            "CTRL" | "CONTROL" => modifiers |= MOD_CONTROL.0,
            "ALT" => modifiers |= MOD_ALT.0,
            "SHIFT" => modifiers |= MOD_SHIFT.0,
            "WIN" | "SUPER" | "META" => modifiers |= MOD_WIN.0,
            other => {
                if key_vk.is_some() {
                    return Err(anyhow!("複数のメインキーは指定できません: {input}"));
                }
                key_vk = Some(parse_vk(other)?);
            }
        }
    }

    let vk = key_vk.ok_or_else(|| anyhow!("メインキーが見つかりません: {input}"))?;
    Ok(ParsedShortcut { modifiers, vk })
}

fn parse_vk(token: &str) -> Result<u32> {
    if token.len() == 1 {
        let ch = token.as_bytes()[0];
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Ok(ch as u32);
        }
    }
    let vk = match token {
        "SPACE" => VK_SPACE.0 as u32,
        "ENTER" | "RETURN" => VK_RETURN.0 as u32,
        "TAB" => VK_TAB.0 as u32,
        "ESC" | "ESCAPE" => VK_ESCAPE.0 as u32,
        "BACKSPACE" | "BACK" => VK_BACK.0 as u32,
        "INSERT" | "INS" => VK_INSERT.0 as u32,
        "DELETE" | "DEL" => VK_DELETE.0 as u32,
        "HOME" => VK_HOME.0 as u32,
        "END" => VK_END.0 as u32,
        "PAGEUP" | "PGUP" => VK_PRIOR.0 as u32,
        "PAGEDOWN" | "PGDN" => VK_NEXT.0 as u32,
        "UP" => VK_UP.0 as u32,
        "DOWN" => VK_DOWN.0 as u32,
        "LEFT" => VK_LEFT.0 as u32,
        "RIGHT" => VK_RIGHT.0 as u32,
        "F1" => VK_F1.0 as u32,
        "F2" => VK_F2.0 as u32,
        "F3" => VK_F3.0 as u32,
        "F4" => VK_F4.0 as u32,
        "F5" => VK_F5.0 as u32,
        "F6" => VK_F6.0 as u32,
        "F7" => VK_F7.0 as u32,
        "F8" => VK_F8.0 as u32,
        "F9" => VK_F9.0 as u32,
        "F10" => VK_F10.0 as u32,
        "F11" => VK_F11.0 as u32,
        "F12" => VK_F12.0 as u32,
        _ => return Err(anyhow!("未対応のキーです: {token}")),
    };
    Ok(vk)
}

struct RebindRequest {
    shortcut: ParsedShortcut,
    result_tx: std::sync::mpsc::Sender<Result<()>>,
}

struct SharedState {
    pending_rebind: Mutex<Option<RebindRequest>>,
}

pub struct GlobalHotkey {
    hwnd_raw: Arc<AtomicUsize>,
    shared: Arc<SharedState>,
}

impl GlobalHotkey {
    pub fn start<F>(initial: &str, on_trigger: F) -> Result<Self>
    where
        F: Fn() + Send + 'static,
    {
        let parsed = parse_shortcut(initial)?;
        let hwnd_raw = Arc::new(AtomicUsize::new(0));
        let shared = Arc::new(SharedState {
            pending_rebind: Mutex::new(None),
        });

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<()>>();
        let hwnd_clone = Arc::clone(&hwnd_raw);
        let shared_clone = Arc::clone(&shared);

        thread::Builder::new()
            .name("hush-hotkey".to_string())
            .spawn(move || unsafe {
                let hinstance = match GetModuleHandleW(None) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(anyhow!("GetModuleHandleW failed: {e}")));
                        return;
                    }
                };

                let class_name = w!("HushWhisperHotkeyWindow");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);

                let hwnd = match CreateWindowExW(
                    Default::default(),
                    class_name,
                    w!("HushWhisperHotkey"),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    Some(hinstance.into()),
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(anyhow!("CreateWindowExW failed: {e}")));
                        return;
                    }
                };

                hwnd_clone.store(hwnd.0 as usize, Ordering::SeqCst);

                let reg_res = RegisterHotKey(
                    Some(hwnd),
                    HOTKEY_ID,
                    HOT_KEY_MODIFIERS(parsed.modifiers),
                    parsed.vk,
                )
                .map_err(|e| anyhow!("ホットキー登録に失敗しました (他アプリと競合の可能性): {e}"));

                let _ = ready_tx.send(reg_res);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID {
                        on_trigger();
                    } else if msg.message == WM_REBIND_HOTKEY {
                        if let Some(req) = shared_clone
                            .pending_rebind
                            .lock()
                            .ok()
                            .and_then(|mut g| g.take())
                        {
                            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                            let res = RegisterHotKey(
                                Some(hwnd),
                                HOTKEY_ID,
                                HOT_KEY_MODIFIERS(req.shortcut.modifiers),
                                req.shortcut.vk,
                            )
                            .map_err(|e| {
                                anyhow!(
                                    "ホットキー登録に失敗しました (他アプリと競合の可能性): {e}"
                                )
                            });
                            let _ = req.result_tx.send(res);
                        }
                    } else {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            })?;

        // Wait for window creation + initial registration
        let init_res = ready_rx
            .recv()
            .map_err(|_| anyhow!("ホットキースレッドの初期化に失敗しました"))?;
        if let Err(e) = init_res {
            log::warn!("Initial hotkey registration failed: {e}");
        }

        Ok(Self { hwnd_raw, shared })
    }

    pub fn rebind(&self, shortcut_str: &str) -> Result<()> {
        let parsed = parse_shortcut(shortcut_str)?;
        let raw = self.hwnd_raw.load(Ordering::SeqCst);
        if raw == 0 {
            return Err(anyhow!("ホットキーウィンドウが未初期化です"));
        }

        let (tx, rx) = std::sync::mpsc::channel();
        {
            let mut guard = self
                .shared
                .pending_rebind
                .lock()
                .map_err(|_| anyhow!("hotkey lock poisoned"))?;
            *guard = Some(RebindRequest {
                shortcut: parsed,
                result_tx: tx,
            });
        }

        unsafe {
            let hwnd = HWND(raw as *mut _);
            PostMessageW(Some(hwnd), WM_REBIND_HOTKEY, WPARAM(0), LPARAM(0))
                .map_err(|e| anyhow!("PostMessageW failed: {e}"))?;
        }

        rx.recv()
            .map_err(|_| anyhow!("ホットキー再登録の応答がありませんでした"))?
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        let raw = self.hwnd_raw.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let hwnd = HWND(raw as *mut _);
                let _ = PostMessageW(Some(hwnd), WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ctrl_space() {
        let p = parse_shortcut("Ctrl+Space").unwrap();
        assert_eq!(p.vk, VK_SPACE.0 as u32);
        assert_ne!(p.modifiers & MOD_CONTROL.0, 0);
    }

    #[test]
    fn parses_alt_shift_f8() {
        let p = parse_shortcut("Alt+Shift+F8").unwrap();
        assert_eq!(p.vk, VK_F8.0 as u32);
        assert_ne!(p.modifiers & MOD_ALT.0, 0);
        assert_ne!(p.modifiers & MOD_SHIFT.0, 0);
    }
}
