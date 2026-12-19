//! `InputHelpers` and `WindowInfo.Activate` on Windows.

use crate::input::{Key, ScrollCommand};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_DOWN,
    VK_ESCAPE, VK_HOME, VK_NEXT, VK_NUMPAD0,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetForegroundWindow, GetParent, GetWindowLongW, GetWindowThreadProcessId,
    SendMessageW, SetCursorPos, SetForegroundWindow, WindowFromPoint, GA_ROOT, GWL_STYLE,
    SB_LINEDOWN, SB_TOP, WM_VSCROLL, WS_CHILD, WS_VSCROLL,
};

/// Whether `VK_NUMPAD0 + digit` is down for the message being handled (`GetKeyState`).
pub fn number_pad_digit_down(digit: u8) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    (unsafe { GetKeyState((VK_NUMPAD0 + digit as u16) as i32) } as u16 & 0x8000) != 0
}

pub fn is_escape_down() -> bool {
    (unsafe { GetAsyncKeyState(VK_ESCAPE as i32) } as u16 & 0x8000) != 0
}

pub fn set_cursor_position(x: i32, y: i32) -> bool {
    unsafe { SetCursorPos(x, y) != 0 }
}

pub fn control_in_region(x: i32, y: i32, fallback_window: u64) -> u64 {
    let control = unsafe { WindowFromPoint(POINT { x, y }) };
    let mut handle = control;
    while !handle.is_null() {
        let style = unsafe { GetWindowLongW(handle, GWL_STYLE) } as u32;
        if (style & WS_VSCROLL) != 0 {
            return handle as u64;
        }
        if (style & WS_CHILD) == 0 {
            break;
        }
        handle = unsafe { GetParent(handle) };
    }
    if !control.is_null() {
        control as u64
    } else {
        fallback_window
    }
}

fn send(inputs: &[INPUT]) -> bool {
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // Home, Down and Page Down are on the extended keypad (`InputManager.IsExtendedKey`).
    let flags = KEYEVENTF_EXTENDEDKEY | if up { KEYEVENTF_KEYUP } else { 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

/// `SetForegroundWindow` on the selected window's top-level window: a detected control cannot be brought to the
/// front itself.
/// Whether `handle` is its own root window (`GetAncestor(GA_ROOT)`), not a child control.
pub fn is_top_level(handle: u64) -> bool {
    let hwnd = handle as HWND;
    !hwnd.is_null() && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd
}

pub fn activate_window(handle: u64) -> bool {
    let hwnd = handle as HWND;
    if hwnd.is_null() {
        return false;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let target = if root.is_null() { hwnd } else { root };
    if unsafe { GetForegroundWindow() } == target {
        return true;
    }
    if unsafe { SetForegroundWindow(target) != 0 } && unsafe { GetForegroundWindow() } == target {
        return true;
    }
    // TRANINC: when ShareX is no longer foreground, attach briefly to the foreground thread so activation succeeds.
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() || foreground == target {
        return foreground == target;
    }
    let fg_thread = unsafe { GetWindowThreadProcessId(foreground, std::ptr::null_mut()) };
    let cur_thread = unsafe { GetCurrentThreadId() };
    if fg_thread != 0 && fg_thread != cur_thread && unsafe { AttachThreadInput(cur_thread, fg_thread, 1) != 0 } {
        let ok = unsafe { SetForegroundWindow(target) != 0 };
        unsafe { AttachThreadInput(cur_thread, fg_thread, 0) };
        return ok;
    }
    false
}

pub fn send_key_press(key: Key) -> bool {
    let vk = match key {
        Key::Home => VK_HOME,
        Key::Down => VK_DOWN,
        Key::PageDown => VK_NEXT,
    };
    send(&[key_input(vk, false), key_input(vk, true)])
}

pub fn send_mouse_wheel(delta: i32) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: delta as u32, dwFlags: MOUSEEVENTF_WHEEL, time: 0, dwExtraInfo: 0 } },
    };
    send(&[input])
}

pub fn send_scroll_message(handle: u64, command: ScrollCommand) -> bool {
    let hwnd = handle as HWND;
    if hwnd.is_null() {
        return false;
    }
    let command = match command {
        ScrollCommand::Top => SB_TOP,
        ScrollCommand::LineDown => SB_LINEDOWN,
    };
    unsafe { SendMessageW(hwnd, WM_VSCROLL, command as usize, 0) };
    true
}
