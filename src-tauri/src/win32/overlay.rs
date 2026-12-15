//! Ultra-lightweight pure Win32 floating subtitle overlay.
//! Zero WebView2 overhead (< 2 MB RAM), draggable without stealing focus, multi-monitor aware.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::thread;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, Ellipse, EndPaint, FillRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DEFAULT_QUALITY, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORD_ELLIPSIS, FF_SWISS, FW_MEDIUM, FW_SEMIBOLD,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, LoadCursorW, PostMessageW,
    RegisterClassExW, SetCursor, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, GWLP_USERDATA, IDC_SIZEALL, LWA_ALPHA, MA_NOACTIVATE, MSG,
    SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_APP, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_PAINT, WM_QUIT, WM_SETCURSOR, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_OVERLAY_UPDATE: u32 = WM_APP + 10;
const WM_OVERLAY_REPOSITION: u32 = WM_APP + 11;
const OVERLAY_WIDTH: i32 = 560;
const OVERLAY_HEIGHT: i32 = 54;
const BOTTOM_MARGIN: i32 = 76;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayStatus {
    Hidden,
    Preview,
    Loading,
    Recording,
    Transcribing,
    Formatting,
}

struct OverlayState {
    status: OverlayStatus,
    text: String,
    position: Option<(i32, i32)>,
    dragging: bool,
    drag_offset: (i32, i32),
    on_position_saved: Option<Box<dyn Fn(i32, i32) + Send>>,
}

pub struct FloatingOverlay {
    hwnd_raw: Arc<AtomicUsize>,
    state: Arc<Mutex<OverlayState>>,
}

impl FloatingOverlay {
    pub fn start<F>(initial_pos: Option<(i32, i32)>, on_position_saved: F) -> Self
    where
        F: Fn(i32, i32) + Send + 'static,
    {
        let hwnd_raw = Arc::new(AtomicUsize::new(0));
        let state = Arc::new(Mutex::new(OverlayState {
            status: OverlayStatus::Hidden,
            text: String::new(),
            position: initial_pos,
            dragging: false,
            drag_offset: (0, 0),
            on_position_saved: Some(Box::new(on_position_saved)),
        }));

        let hwnd_clone = Arc::clone(&hwnd_raw);
        let state_clone = Arc::clone(&state);

        let _ = thread::Builder::new()
            .name("hush-overlay".to_string())
            .spawn(move || unsafe {
                let Ok(hinstance) = GetModuleHandleW(None) else {
                    return;
                };

                let class_name = w!("HushWhisperOverlayClass");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(overlay_wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassExW(&wc);

                let (x, y) = resolve_initial_position(initial_pos);

                // Omit WS_EX_TRANSPARENT so the pill can be dragged; WM_MOUSEACTIVATE returns
                // MA_NOACTIVATE + WS_EX_NOACTIVATE so dragging never steals keyboard focus.
                let ex_style =
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;

                let Ok(hwnd) = CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("HushWhisperOverlay"),
                    WS_POPUP,
                    x,
                    y,
                    OVERLAY_WIDTH,
                    OVERLAY_HEIGHT,
                    None,
                    None,
                    Some(hinstance.into()),
                    None,
                ) else {
                    return;
                };

                let state_ptr = Arc::into_raw(state_clone) as isize;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr);

                // Rounded pill region + slight translucency
                let rgn = CreateRoundRectRgn(0, 0, OVERLAY_WIDTH + 1, OVERLAY_HEIGHT + 1, 24, 24);
                let _ = SetWindowRgn(hwnd, Some(rgn), false);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 236, LWA_ALPHA);

                hwnd_clone.store(hwnd.0 as usize, Ordering::SeqCst);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_OVERLAY_UPDATE {
                        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
                        if !ptr.is_null() {
                            if let Ok(guard) = (*ptr).lock() {
                                if guard.status == OverlayStatus::Hidden {
                                    let _ = ShowWindow(hwnd, SW_HIDE);
                                } else {
                                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                                    let _ = InvalidateRect(Some(hwnd), None, true);
                                }
                            }
                        }
                    } else if msg.message == WM_OVERLAY_REPOSITION {
                        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
                        if !ptr.is_null() {
                            let target = (*ptr).lock().ok().and_then(|g| g.position);
                            let (nx, ny) = resolve_initial_position(target);
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    } else {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                // Reclaim Arc on thread exit
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    let _ = Arc::from_raw(ptr);
                }
            });

        Self { hwnd_raw, state }
    }

    pub fn update(&self, status: OverlayStatus, text: impl Into<String>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.status = status;
            guard.text = text.into();
        }
        self.post(WM_OVERLAY_UPDATE);
    }

    pub fn set_position(&self, pos: Option<(i32, i32)>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.position = pos;
        }
        self.post(WM_OVERLAY_REPOSITION);
    }

    pub fn hide(&self) {
        self.update(OverlayStatus::Hidden, "");
    }

    fn post(&self, message: u32) {
        let raw = self.hwnd_raw.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(raw as *mut _)),
                    message,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

impl Drop for FloatingOverlay {
    fn drop(&mut self) {
        let raw = self.hwnd_raw.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

unsafe fn default_center_position() -> (i32, i32) {
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    (
        (screen_w - OVERLAY_WIDTH) / 2,
        screen_h - OVERLAY_HEIGHT - BOTTOM_MARGIN,
    )
}

unsafe fn clamp_to_virtual_screen(x: i32, y: i32) -> (i32, i32) {
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(OVERLAY_WIDTH);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(OVERLAY_HEIGHT);

    let max_x = vx + vw - OVERLAY_WIDTH;
    let max_y = vy + vh - OVERLAY_HEIGHT;
    (x.clamp(vx, max_x), y.clamp(vy, max_y))
}

unsafe fn resolve_initial_position(pos: Option<(i32, i32)>) -> (i32, i32) {
    match pos {
        Some((x, y)) => unsafe { clamp_to_virtual_screen(x, y) },
        None => unsafe { default_center_position() },
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => unsafe {
            if let Ok(cursor) = LoadCursorW(None, IDC_SIZEALL) {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        },
        WM_LBUTTONDOWN => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
            if !state_ptr.is_null() {
                let mut pt = POINT::default();
                let mut rect = RECT::default();
                if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() {
                    if let Ok(mut guard) = (*state_ptr).lock() {
                        guard.dragging = true;
                        guard.drag_offset = (pt.x - rect.left, pt.y - rect.top);
                    }
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        },
        WM_MOUSEMOVE => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
            if !state_ptr.is_null() {
                let drag_info = (*state_ptr)
                    .lock()
                    .ok()
                    .and_then(|g| g.dragging.then_some(g.drag_offset));
                if let Some((ox, oy)) = drag_info {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() {
                        let (nx, ny) = clamp_to_virtual_screen(pt.x - ox, pt.y - oy);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
            LRESULT(0)
        },
        WM_LBUTTONUP | WM_CAPTURECHANGED => unsafe {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
            if !state_ptr.is_null() {
                let mut final_pos = None;
                if let Ok(mut guard) = (*state_ptr).lock() {
                    if guard.dragging {
                        guard.dragging = false;
                        let mut rect = RECT::default();
                        if GetWindowRect(hwnd, &mut rect).is_ok() {
                            guard.position = Some((rect.left, rect.top));
                            final_pos = Some((rect.left, rect.top));
                        }
                    }
                }
                if msg == WM_LBUTTONUP {
                    let _ = ReleaseCapture();
                }
                if let Some((x, y)) = final_pos {
                    if let Ok(guard) = (*state_ptr).lock() {
                        if let Some(ref cb) = guard.on_position_saved {
                            cb(x, y);
                        }
                    }
                }
            }
            LRESULT(0)
        },
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);

            // Background (#18181B)
            let bg_brush = CreateSolidBrush(COLORREF(0x001B1818));
            let full_rect = RECT {
                left: 0,
                top: 0,
                right: OVERLAY_WIDTH,
                bottom: OVERLAY_HEIGHT,
            };
            FillRect(hdc, &full_rect, bg_brush);
            let _ = DeleteObject(bg_brush.into());

            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<OverlayState>;
            let (status, text) = if !state_ptr.is_null() {
                (*state_ptr)
                    .lock()
                    .map(|g| (g.status, g.text.clone()))
                    .unwrap_or((OverlayStatus::Hidden, String::new()))
            } else {
                (OverlayStatus::Hidden, String::new())
            };

            // Status indicator dot (BGR color format in Win32 COLORREF)
            let (dot_color, badge_label) = match status {
                OverlayStatus::Preview => (COLORREF(0x0081B910), "位置調整"),    // Emerald
                OverlayStatus::Loading => (COLORREF(0x00F6823B), "読込中"),     // Blue
                OverlayStatus::Recording => (COLORREF(0x004444EF), "録音中"),   // Red
                OverlayStatus::Transcribing => (COLORREF(0x000B9EF5), "認識中"), // Amber
                OverlayStatus::Formatting => (COLORREF(0x00F65C8B), "整形中"),  // Violet
                OverlayStatus::Hidden => (COLORREF(0x0071717A), ""),
            };

            let dot_brush = CreateSolidBrush(dot_color);
            let dot_pen = CreatePen(PS_SOLID, 1, dot_color);
            let old_brush = SelectObject(hdc, dot_brush.into());
            let old_pen = SelectObject(hdc, dot_pen.into());
            let _ = Ellipse(hdc, 20, 21, 32, 33);
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            let _ = DeleteObject(dot_brush.into());
            let _ = DeleteObject(dot_pen.into());

            let _ = SetBkMode(hdc, TRANSPARENT);

            if !badge_label.is_empty() {
                let badge_font = CreateFontW(
                    18,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    DEFAULT_QUALITY,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    w!("Yu Gothic UI"),
                );
                let old_font = SelectObject(hdc, badge_font.into());
                SetTextColor(hdc, COLORREF(0x00D4D4D8));
                let mut badge_rect = RECT {
                    left: 42,
                    top: 0,
                    right: 120,
                    bottom: OVERLAY_HEIGHT,
                };
                let mut badge_w: Vec<u16> = badge_label.encode_utf16().collect();
                DrawTextW(
                    hdc,
                    &mut badge_w,
                    &mut badge_rect,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(hdc, old_font);
                let _ = DeleteObject(badge_font.into());
            }

            // Live subtitle / hint text
            let display_text = if text.is_empty() {
                match status {
                    OverlayStatus::Preview => "ドラッグして好きな位置へ移動できます".to_string(),
                    OverlayStatus::Recording => "話してください…（ドラッグで移動可）".to_string(),
                    OverlayStatus::Loading => "音声モデルを読み込んでいます…".to_string(),
                    OverlayStatus::Transcribing => "文字起こし中…".to_string(),
                    OverlayStatus::Formatting => "LLM で文章整形中…".to_string(),
                    OverlayStatus::Hidden => String::new(),
                }
            } else {
                let chars: Vec<char> = text.chars().collect();
                if chars.len() > 26 {
                    format!("…{}", chars[chars.len() - 25..].iter().collect::<String>())
                } else {
                    text
                }
            };
            if !display_text.is_empty() {
                let body_font = CreateFontW(
                    20,
                    0,
                    0,
                    0,
                    FW_MEDIUM.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    DEFAULT_QUALITY,
                    (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                    w!("Yu Gothic UI"),
                );
                let old_font2 = SelectObject(hdc, body_font.into());
                SetTextColor(hdc, COLORREF(0x00FAFAFA));
                let mut text_rect = RECT {
                    left: 122,
                    top: 0,
                    right: OVERLAY_WIDTH - 20,
                    bottom: OVERLAY_HEIGHT,
                };
                let mut body_w: Vec<u16> = display_text.encode_utf16().collect();
                DrawTextW(
                    hdc,
                    &mut body_w,
                    &mut text_rect,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_WORD_ELLIPSIS,
                );
                SelectObject(hdc, old_font2);
                let _ = DeleteObject(body_font.into());
            }

            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
