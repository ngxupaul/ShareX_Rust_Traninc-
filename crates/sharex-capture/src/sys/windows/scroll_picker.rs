//! TRANINC live scrolling capture picker (`ScrollingCapturePicker.cs`):
//!
//! Picks a window, child control, or dragged box *live* without opening a fullscreen overlay that
//! covers monitors or takes focus (which causes web apps to fire `visibilitychange`/`focus` and
//! reload stale data under the user's hands).
//!
//! Only four 3px red click-through, non-activating border windows and a small dark hint bar are
//! placed on screen; mouse clicks and Esc are intercepted by low-level hooks (`WH_MOUSE_LL` and
//! `WH_KEYBOARD_LL`) on a dedicated high-priority thread.

use crate::sys::windows::window_list::{cursor_position, window_rectangles};
use crate::{PixelRect, WindowInfo, WindowKind};
use anyhow::{anyhow, Result};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT,
    WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, HBRUSH, HFONT, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetSystemMetrics, HHOOK, HWND_TOPMOST, KBDLLHOOKSTRUCT, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostThreadMessageW, RegisterClassExW,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const FRAME_THICKNESS: i32 = 3;
const DRAG_THRESHOLD: i32 = 6;
const MINIMUM_BOX_SIZE: u32 = 20;
const POLL_INTERVAL: Duration = Duration::from_millis(12);
const TIMEOUT: Duration = Duration::from_secs(120);

/// RGB(229, 57, 53) in Win32 COLORREF (0x00BBGGRR).
const ACCENT_RED: u32 = 0x0035_39E5;
const HINT_BG: u32 = 0x0020_2020;
const HINT_TEXT: u32 = 0x00FF_FFFF;

const HTTRANSPARENT: isize = -1;
const MA_NOACTIVATE: isize = 3;
const VK_ESCAPE: u32 = 0x1B;

static PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickerInputKind {
    LeftDown,
    LeftUp,
    RightUp,
    Escape,
}

#[derive(Clone, Copy, Debug)]
struct PickerInput {
    kind: PickerInputKind,
    x: i32,
    y: i32,
}

struct HookShared {
    queue: Mutex<VecDeque<PickerInput>>,
    left: AtomicBool,
    right: AtomicBool,
    middle: AtomicBool,
    side: AtomicBool,
    escape: AtomicBool,
}

impl HookShared {
    fn new() -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            left: AtomicBool::new(false),
            right: AtomicBool::new(false),
            middle: AtomicBool::new(false),
            side: AtomicBool::new(false),
            escape: AtomicBool::new(false),
        }
    }

    fn push(&self, kind: PickerInputKind, x: i32, y: i32) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(PickerInput { kind, x, y });
        }
    }

    fn pop(&self) -> Option<PickerInput> {
        self.queue.lock().ok().and_then(|mut q| q.pop_front())
    }
}

static ACTIVE_HOOK: Mutex<Option<Arc<HookShared>>> = Mutex::new(None);

struct HintPaintState {
    hwnd: usize,
    text: Vec<u16>,
    font: usize,
    pad_x: i32,
    pad_y: i32,
}

static HINT_STATE: Mutex<Option<HintPaintState>> = Mutex::new(None);

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn frame_class_name() -> &'static [u16] {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    NAME.get_or_init(|| to_wide("TranincPickerFrameRs"))
}

fn hint_class_name() -> &'static [u16] {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    NAME.get_or_init(|| to_wide("TranincPickerHintRs"))
}

fn ensure_window_classes() -> Result<()> {
    static REGISTERED: OnceLock<std::result::Result<(), u32>> = OnceLock::new();
    let res = *REGISTERED.get_or_init(|| unsafe {
        let hinst = GetModuleHandleW(null());
        let brush = CreateSolidBrush(ACCENT_RED);
        if let Err(e) = register_class(hinst, frame_class_name(), brush) {
            DeleteObject(brush);
            return Err(e);
        }
        if let Err(e) = register_class(hinst, hint_class_name(), null_mut()) {
            return Err(e);
        }
        Ok(())
    });
    res.map_err(|e| anyhow!("RegisterClassExW failed with error {e}"))
}

unsafe fn register_class(
    hinst: HINSTANCE,
    class_name: &[u16],
    background: HBRUSH,
) -> std::result::Result<(), u32> {
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(picker_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: background,
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: null_mut(),
    };
    if unsafe { RegisterClassExW(&wc) } == 0 {
        let err = unsafe { GetLastError() };
        if err != ERROR_CLASS_ALREADY_EXISTS {
            return Err(err);
        }
    }
    Ok(())
}

unsafe extern "system" fn picker_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_ERASEBKGND => {
            let is_hint = HINT_STATE
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.hwnd == hwnd as usize))
                .unwrap_or(false);
            if is_hint {
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_PAINT => {
            let is_hint = HINT_STATE
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.hwnd == hwnd as usize))
                .unwrap_or(false);
            if is_hint {
                unsafe { paint_hint(hwnd) };
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn paint_hint(hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }

        let mut client: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut client);

        let bg = CreateSolidBrush(HINT_BG);
        FillRect(hdc, &client, bg);
        DeleteObject(bg);

        let accent = CreateSolidBrush(ACCENT_RED);
        let top = RECT { left: 0, top: 0, right: client.right, bottom: 2 };
        let bottom = RECT {
            left: 0,
            top: (client.bottom - 2).max(0),
            right: client.right,
            bottom: client.bottom,
        };
        FillRect(hdc, &top, accent);
        FillRect(hdc, &bottom, accent);
        DeleteObject(accent);

        if let Ok(guard) = HINT_STATE.lock() {
            if let Some(state) = guard.as_ref().filter(|s| s.hwnd == hwnd as usize) {
                let font = state.font as HFONT;
                let old_font = if !font.is_null() {
                    SelectObject(hdc, font as *mut c_void)
                } else {
                    null_mut()
                };
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, HINT_TEXT);
                let mut text_rect = RECT {
                    left: client.left + state.pad_x,
                    top: client.top + state.pad_y,
                    right: client.right - state.pad_x,
                    bottom: client.bottom - state.pad_y,
                };
                let len = state.text.len().saturating_sub(1) as i32;
                DrawTextW(hdc, state.text.as_ptr(), len, &mut text_rect, DT_CENTER | DT_NOPREFIX);
                if !old_font.is_null() {
                    SelectObject(hdc, old_font);
                }
            }
        }

        EndPaint(hwnd, &ps);
    }
}

fn mul_div(n: i32, num: i32, den: i32) -> i32 {
    ((n as i64) * (num as i64) / (den.max(1) as i64)) as i32
}

unsafe fn create_overlay_window(class_name: &[u16], width: i32, height: i32) -> Result<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return Err(anyhow!("CreateWindowExW failed with error {}", GetLastError()));
        }
        Ok(hwnd)
    }
}

unsafe fn place_window(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

unsafe fn hide_window(hwnd: HWND) {
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );
    }
}

struct PickerFrame {
    edges: [HWND; 4],
    shown: Option<PixelRect>,
}

impl PickerFrame {
    fn new() -> Result<Self> {
        ensure_window_classes()?;
        let mut edges = [null_mut(); 4];
        for slot in &mut edges {
            match unsafe { create_overlay_window(frame_class_name(), 1, 1) } {
                Ok(h) => *slot = h,
                Err(e) => {
                    for existing in edges {
                        if !existing.is_null() {
                            unsafe { DestroyWindow(existing) };
                        }
                    }
                    return Err(e);
                }
            }
        }
        Ok(Self { edges, shown: None })
    }

    fn show(&mut self, rect: PixelRect) {
        if self.shown == Some(rect) {
            return;
        }
        self.shown = Some(rect);
        let w = rect.width as i32;
        let h = rect.height as i32;
        let t = (w.min(h) / 2).clamp(1, FRAME_THICKNESS);
        let side_h = (h - t * 2).max(1);
        unsafe {
            place_window(self.edges[0], rect.x, rect.y, w, t);
            place_window(self.edges[1], rect.x, rect.y + h - t, w, t);
            place_window(self.edges[2], rect.x, rect.y + t, t, side_h);
            place_window(self.edges[3], rect.x + w - t, rect.y + t, t, side_h);
        }
    }

    fn hide(&mut self) {
        if self.shown.take().is_none() {
            return;
        }
        for edge in self.edges {
            if !edge.is_null() {
                unsafe { hide_window(edge) };
            }
        }
    }
}

impl Drop for PickerFrame {
    fn drop(&mut self) {
        for edge in &mut self.edges {
            if !edge.is_null() {
                unsafe { DestroyWindow(*edge) };
                *edge = null_mut();
            }
        }
    }
}

struct PickerHint {
    hwnd: HWND,
}

impl PickerHint {
    fn show(text: &str) -> Result<Self> {
        ensure_window_classes()?;
        let work = active_monitor_work_area();
        let hwnd = unsafe { create_overlay_window(hint_class_name(), 10, 10)? };

        // Place briefly on the target monitor so GetDpiForWindow reads that monitor's DPI.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                work.x + work.width as i32 / 2,
                work.y + work.height as i32 / 2,
                10,
                10,
                SWP_NOACTIVATE,
            );
        }

        let dpi = unsafe {
            windows::Win32::UI::HiDpi::GetDpiForWindow(windows::Win32::Foundation::HWND(hwnd))
        };
        let scale = if dpi == 0 { 96 } else { dpi as i32 };
        let face = to_wide("Segoe UI");
        let font = unsafe {
            CreateFontW(
                -mul_div(15, scale, 96),
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                face.as_ptr(),
            )
        };

        let wide_text = to_wide(text);
        let text_len = wide_text.len().saturating_sub(1) as i32;
        let mut measure = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            let hdc = GetDC(hwnd);
            if !hdc.is_null() {
                let old = if !font.is_null() {
                    SelectObject(hdc, font as *mut c_void)
                } else {
                    null_mut()
                };
                DrawTextW(hdc, wide_text.as_ptr(), text_len, &mut measure, DT_CALCRECT | DT_NOPREFIX);
                if !old.is_null() {
                    SelectObject(hdc, old);
                }
                ReleaseDC(hwnd, hdc);
            }
        }

        let pad_x = mul_div(18, scale, 96);
        let pad_y = mul_div(10, scale, 96);
        let width = (measure.right - measure.left) + pad_x * 2;
        let height = (measure.bottom - measure.top) + pad_y * 2;
        let x = work.x + (work.width as i32 - width) / 2;
        let y = work.y + work.height as i32 - height - mul_div(72, scale, 96);

        if let Ok(mut guard) = HINT_STATE.lock() {
            *guard = Some(HintPaintState {
                hwnd: hwnd as usize,
                text: wide_text,
                font: font as usize,
                pad_x,
                pad_y,
            });
        }

        unsafe {
            place_window(hwnd, x, y, width, height);
            InvalidateRect(hwnd, null(), 1);
        }

        Ok(Self { hwnd })
    }
}

impl Drop for PickerHint {
    fn drop(&mut self) {
        if let Ok(mut guard) = HINT_STATE.lock() {
            if let Some(state) = guard.take() {
                if state.font != 0 {
                    unsafe { DeleteObject(state.font as *mut c_void) };
                }
            }
        }
        if !self.hwnd.is_null() {
            unsafe { DestroyWindow(self.hwnd) };
            self.hwnd = null_mut();
        }
    }
}

fn active_monitor_work_area() -> PixelRect {
    let (cx, cy) = cursor_position().unwrap_or((0, 0));
    unsafe {
        let mon = MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if !mon.is_null() && GetMonitorInfoW(mon, &mut info) != 0 {
            let r = info.rcWork;
            return PixelRect {
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(1) as u32,
                height: (r.bottom - r.top).max(1) as u32,
            };
        }
    }
    virtual_screen_bounds()
}

fn virtual_screen_bounds() -> PixelRect {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1) as u32;
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1) as u32;
        PixelRect { x, y, width: w, height: h }
    }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Ok(guard) = ACTIVE_HOOK.lock() {
            if let Some(shared) = guard.as_ref() {
                let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
                let (x, y) = (info.pt.x, info.pt.y);
                match wparam as u32 {
                    WM_LBUTTONDOWN => {
                        shared.left.store(true, Ordering::Relaxed);
                        shared.push(PickerInputKind::LeftDown, x, y);
                        return 1;
                    }
                    WM_LBUTTONUP => {
                        if shared.left.swap(false, Ordering::Relaxed) {
                            shared.push(PickerInputKind::LeftUp, x, y);
                            return 1;
                        }
                    }
                    WM_RBUTTONDOWN => {
                        shared.right.store(true, Ordering::Relaxed);
                        return 1;
                    }
                    WM_RBUTTONUP => {
                        if shared.right.swap(false, Ordering::Relaxed) {
                            shared.push(PickerInputKind::RightUp, x, y);
                            return 1;
                        }
                    }
                    WM_MBUTTONDOWN => {
                        shared.middle.store(true, Ordering::Relaxed);
                        return 1;
                    }
                    WM_MBUTTONUP => {
                        if shared.middle.swap(false, Ordering::Relaxed) {
                            return 1;
                        }
                    }
                    WM_XBUTTONDOWN => {
                        shared.side.store(true, Ordering::Relaxed);
                        return 1;
                    }
                    WM_XBUTTONUP => {
                        if shared.side.swap(false, Ordering::Relaxed) {
                            return 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if info.vkCode == VK_ESCAPE {
            if let Ok(guard) = ACTIVE_HOOK.lock() {
                if let Some(shared) = guard.as_ref() {
                    match wparam as u32 {
                        WM_KEYDOWN | WM_SYSKEYDOWN => {
                            if !shared.escape.swap(true, Ordering::Relaxed) {
                                shared.push(PickerInputKind::Escape, 0, 0);
                            }
                            return 1;
                        }
                        WM_KEYUP | WM_SYSKEYUP => {
                            if shared.escape.swap(false, Ordering::Relaxed) {
                                return 1;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

struct PickerInputHook {
    shared: Arc<HookShared>,
    stop: Arc<AtomicBool>,
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PickerInputHook {
    fn start() -> Result<Self> {
        let shared = Arc::new(HookShared::new());
        if let Ok(mut guard) = ACTIVE_HOOK.lock() {
            *guard = Some(shared.clone());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<u32>>(1);

        let thread = std::thread::Builder::new()
            .name("traninc-scroll-picker-hook".into())
            .spawn(move || unsafe {
                let tid = GetCurrentThreadId();
                // Create thread message queue before Drop can post WM_QUIT.
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);

                let module = GetModuleHandleW(null());
                let mouse_hook: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), module, 0);
                if mouse_hook.is_null() {
                    let _ = tx.send(Err(anyhow!("SetWindowsHookExW(WH_MOUSE_LL) failed: {}", GetLastError())));
                    return;
                }
                let kb_hook: HHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), module, 0);
                if kb_hook.is_null() {
                    let err = GetLastError();
                    UnhookWindowsHookEx(mouse_hook);
                    let _ = tx.send(Err(anyhow!("SetWindowsHookExW(WH_KEYBOARD_LL) failed: {err}")));
                    return;
                }

                let _ = tx.send(Ok(tid));

                while !stop_bg.load(Ordering::Relaxed) {
                    let res = GetMessageW(&mut msg, null_mut(), 0, 0);
                    if res <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                UnhookWindowsHookEx(kb_hook);
                UnhookWindowsHookEx(mouse_hook);
            })?;

        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self { shared, stop, thread_id, thread: Some(thread) }),
            Ok(Err(e)) => {
                if let Ok(mut guard) = ACTIVE_HOOK.lock() {
                    *guard = None;
                }
                let _ = thread.join();
                Err(e)
            }
            Err(e) => {
                if let Ok(mut guard) = ACTIVE_HOOK.lock() {
                    *guard = None;
                }
                let _ = thread.join();
                Err(anyhow!("picker hook startup failed: {e}"))
            }
        }
    }
}

impl Drop for PickerInputHook {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Ok(mut guard) = ACTIVE_HOOK.lock() {
            *guard = None;
        }
    }
}

fn pump_thread_messages() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub(crate) fn drag_rect(from: (i32, i32), to: (i32, i32), screen: PixelRect) -> PixelRect {
    let s_left = screen.x;
    let s_top = screen.y;
    let s_right = screen.right();
    let s_bottom = screen.bottom();
    let left = from.0.min(to.0).clamp(s_left, (s_right - 1).max(s_left));
    let top = from.1.min(to.1).clamp(s_top, (s_bottom - 1).max(s_top));
    let right = from.0.max(to.0).clamp(left + 1, s_right.max(left + 1));
    let bottom = from.1.max(to.1).clamp(top + 1, s_bottom.max(top + 1));
    PixelRect {
        x: left,
        y: top,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    }
}

pub(crate) fn find_candidate(windows: &[WindowInfo], x: i32, y: i32) -> Option<&WindowInfo> {
    windows
        .iter()
        .find(|w| w.bounds.width > 0 && w.bounds.height > 0 && w.bounds.contains(x, y))
}

pub(crate) fn find_top_level_window(
    windows: &[WindowInfo],
    candidate: Option<&WindowInfo>,
    rect: PixelRect,
) -> Option<WindowInfo> {
    if let Some(c) = candidate {
        if c.kind == WindowKind::Window {
            return Some(c.clone());
        }
    }
    let cx = rect.x + (rect.width as i32) / 2;
    let cy = rect.y + (rect.height as i32) / 2;
    windows
        .iter()
        .find(|w| w.kind == WindowKind::Window && w.bounds.contains(cx, cy))
        .cloned()
}

fn chebyshev_distance(a: (i32, i32), b: (i32, i32)) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Runs TRANINC's live scrolling capture picker synchronously (call from a background thread).
///
/// - `Ok(Some((rect, top_level_window)))` when a window, control, or dragged box is picked.
/// - `Ok(None)` when cancelled (Esc, right-click, timeout, or another picker is already active).
/// - `Err(_)` when hooks or overlay windows could not be created (caller should fall back to
///   `sharex_region::start`).
pub fn pick_live_region(hint: &str) -> Result<Option<(PixelRect, WindowInfo)>> {
    if PICKER_ACTIVE.swap(true, Ordering::AcqRel) {
        return Ok(None);
    }
    struct ActiveGuard;
    impl Drop for ActiveGuard {
        fn drop(&mut self) {
            PICKER_ACTIVE.store(false, Ordering::Release);
        }
    }
    let _active = ActiveGuard;

    let windows = window_rectangles(true);
    let screen = virtual_screen_bounds();

    // Rust drops locals in reverse declaration order: `hook` is dropped FIRST so clicks are never
    // held back while `hint_win` and `frame` are destroyed.
    let mut frame = PickerFrame::new()?;
    let _hint_win = PickerHint::show(hint)?;
    let hook = PickerInputHook::start()?;

    let mut press_point = (0i32, 0i32);
    let mut pressed = false;
    let mut dragging = false;
    let deadline = Instant::now() + TIMEOUT;

    while Instant::now() < deadline {
        pump_thread_messages();
        std::thread::sleep(POLL_INTERVAL);
        pump_thread_messages();

        while let Some(input) = hook.shared.pop() {
            match input.kind {
                PickerInputKind::Escape | PickerInputKind::RightUp => return Ok(None),
                PickerInputKind::LeftDown => {
                    pressed = true;
                    dragging = false;
                    press_point = (input.x, input.y);
                }
                PickerInputKind::LeftUp => {
                    if !pressed {
                        continue;
                    }
                    pressed = false;

                    if dragging {
                        let box_rect = drag_rect(press_point, (input.x, input.y), screen);
                        if box_rect.width >= MINIMUM_BOX_SIZE && box_rect.height >= MINIMUM_BOX_SIZE
                        {
                            if let Some(win) = find_top_level_window(&windows, None, box_rect) {
                                return Ok(Some((box_rect, win)));
                            }
                        }
                    }

                    if let Some(candidate) = find_candidate(&windows, press_point.0, press_point.1)
                    {
                        if let Some(win) =
                            find_top_level_window(&windows, Some(candidate), candidate.bounds)
                        {
                            return Ok(Some((candidate.bounds, win)));
                        }
                    }

                    dragging = false;
                }
            }
        }

        let cursor = cursor_position().unwrap_or(press_point);
        if pressed {
            if !dragging && chebyshev_distance(press_point, cursor) >= DRAG_THRESHOLD {
                dragging = true;
            }
            if dragging {
                frame.show(drag_rect(press_point, cursor, screen));
                continue;
            }
        }

        let target = if pressed { press_point } else { cursor };
        if let Some(hovered) = find_candidate(&windows, target.0, target.1) {
            frame.show(hovered.bounds);
        } else {
            frame.hide();
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(handle: u64, kind: WindowKind, x: i32, y: i32, w: u32, h: u32) -> WindowInfo {
        WindowInfo {
            title: format!("win-{handle}"),
            app_name: String::new(),
            pid: 1,
            bounds: PixelRect { x, y, width: w, height: h },
            handle,
            kind,
        }
    }

    #[test]
    fn drag_rect_normalizes_and_clamps_to_screen() {
        let screen = PixelRect { x: -1920, y: 0, width: 3840, height: 1080 };
        let r = drag_rect((200, 300), (50, 100), screen);
        assert_eq!(r, PixelRect { x: 50, y: 100, width: 150, height: 200 });

        let clamped = drag_rect((-2500, -50), (2500, 1500), screen);
        assert_eq!(clamped, screen);
    }

    #[test]
    fn candidate_and_top_level_resolution_match_csharp_rules() {
        let windows = vec![
            win(10, WindowKind::Control, 120, 120, 300, 400),
            win(1, WindowKind::Window, 100, 100, 800, 600),
            win(2, WindowKind::Window, 0, 0, 1920, 1080),
        ];

        // Clicking inside control picks the control rectangle but returns its top-level window.
        let cand = find_candidate(&windows, 200, 200).unwrap();
        assert_eq!(cand.handle, 10);
        let top = find_top_level_window(&windows, Some(cand), cand.bounds).unwrap();
        assert_eq!(top.handle, 1);

        // Dragging a custom box finds the top-level window holding its center.
        let box_rect = PixelRect { x: 450, y: 200, width: 300, height: 300 };
        let top = find_top_level_window(&windows, None, box_rect).unwrap();
        assert_eq!(top.handle, 1);
    }
}
