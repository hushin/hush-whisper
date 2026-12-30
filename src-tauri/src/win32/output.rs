use crate::config::OutputMode;
use anyhow::{anyhow, Result};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_INSERT, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};

const CF_UNICODETEXT: u32 = 13;

pub fn deliver_text(text: &str, mode: OutputMode, insert_newline: bool) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }

    let final_text = if insert_newline {
        format!("{text}\r\n")
    } else {
        text.to_string()
    };

    match mode {
        OutputMode::ClipboardOnly => set_clipboard_text(&final_text),
        OutputMode::Both => {
            set_clipboard_text(&final_text)?;
            wait_for_modifiers_released();
            thread::sleep(Duration::from_millis(40));
            send_paste_shortcut()
        }
        OutputMode::DirectInput => {
            let previous = get_clipboard_text().ok();
            set_clipboard_text(&final_text)?;
            wait_for_modifiers_released();
            thread::sleep(Duration::from_millis(40));
            let paste_res = send_paste_shortcut();
            if let Some(prev) = previous {
                // Allow slower Electron/browser/WinUI targets enough time to consume clipboard
                thread::sleep(Duration::from_millis(250));
                let _ = set_clipboard_text(&prev);
            }
            paste_res
        }
    }
}

/// Waits until the user releases hotkey modifier keys (e.g. Ctrl from Ctrl+Space).
/// Because sherpa-onnx/Parakeet finishes in ~150ms, Ctrl is often still physically pressed!
fn wait_for_modifiers_released() {
    let modifiers = [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ];

    let deadline = Instant::now() + Duration::from_millis(600);
    while Instant::now() < deadline {
        let any_down = modifiers
            .iter()
            .any(|&vk| unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 });
        if !any_down {
            return;
        }
        thread::sleep(Duration::from_millis(15));
    }
}

pub fn set_clipboard_text(text: &str) -> Result<()> {
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = utf16.len() * std::mem::size_of::<u16>();

    unsafe {
        open_clipboard_with_retry()?;
        let res = (|| -> Result<()> {
            EmptyClipboard().map_err(|e| anyhow!("EmptyClipboard failed: {e}"))?;
            let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|e| anyhow!("GlobalAlloc failed: {e}"))?;
            let ptr_mem = GlobalLock(hmem) as *mut u16;
            if ptr_mem.is_null() {
                return Err(anyhow!("GlobalLock returned null"));
            }
            ptr::copy_nonoverlapping(utf16.as_ptr(), ptr_mem, utf16.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0)))
                .map_err(|e| anyhow!("SetClipboardData failed: {e}"))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

pub fn get_clipboard_text() -> Result<String> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return Err(anyhow!("clipboard has no unicode text"));
        }
        open_clipboard_with_retry()?;
        let res = (|| -> Result<String> {
            let handle = GetClipboardData(CF_UNICODETEXT)
                .map_err(|e| anyhow!("GetClipboardData failed: {e}"))?;
            let hglobal = HGLOBAL(handle.0);
            let ptr_mem = GlobalLock(hglobal) as *const u16;
            if ptr_mem.is_null() {
                return Err(anyhow!("GlobalLock returned null"));
            }
            let mut len = 0usize;
            while *ptr_mem.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr_mem, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Ok(text)
        })();
        let _ = CloseClipboard();
        res
    }
}

unsafe fn open_clipboard_with_retry() -> Result<()> {
    for _ in 0..8 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(12));
    }
    Err(anyhow!("クリップボードを開けませんでした"))
}

fn key_input(vk: VIRTUAL_KEY, extra_flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: extra_flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Sends Shift+Insert (with hardware scan codes and key-hold separation so target apps
/// reliably observe Shift held during WM_KEYDOWN(VK_INSERT)), falling back to Ctrl+V if blocked.
pub fn send_paste_shortcut() -> Result<()> {
    let down = [
        key_input(VK_LSHIFT, Default::default()),
        key_input(VK_INSERT, KEYEVENTF_EXTENDEDKEY),
    ];
    let up = [
        key_input(VK_INSERT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        key_input(VK_LSHIFT, KEYEVENTF_KEYUP),
    ];

    let sent_down = unsafe { SendInput(&down, std::mem::size_of::<INPUT>() as i32) };
    if sent_down == down.len() as u32 {
        thread::sleep(Duration::from_millis(15));
        let sent_up = unsafe { SendInput(&up, std::mem::size_of::<INPUT>() as i32) };
        if sent_up == up.len() as u32 {
            return Ok(());
        }
    }

    log::warn!(
        "Shift+Insert SendInput incomplete (down={sent_down}), trying Ctrl+V fallback"
    );
    let ctrl_down = [
        key_input(VK_LCONTROL, Default::default()),
        key_input(VK_V, Default::default()),
    ];
    let ctrl_up = [
        key_input(VK_V, KEYEVENTF_KEYUP),
        key_input(VK_LCONTROL, KEYEVENTF_KEYUP),
    ];
    let s1 = unsafe { SendInput(&ctrl_down, std::mem::size_of::<INPUT>() as i32) };
    thread::sleep(Duration::from_millis(15));
    let s2 = unsafe { SendInput(&ctrl_up, std::mem::size_of::<INPUT>() as i32) };
    if s1 != ctrl_down.len() as u32 || s2 != ctrl_up.len() as u32 {
        return Err(anyhow!(
            "SendInput failed (target window may be elevated/Admin): down={s1}, up={s2}"
        ));
    }
    Ok(())
}

/// Incrementally injects Unicode characters via SendInput (used by experimental streaming DirectType mode).
pub fn send_unicode_text(text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }

    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: Default::default(),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }

    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        return Err(anyhow!(
            "SendInput(Unicode) sent {sent}/{} events",
            inputs.len()
        ));
    }
    Ok(())
}
