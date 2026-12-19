//! Windows: the accent color and its change event from WinRT's `UISettings`, the API Avalonia's
//! `Win32PlatformSettings` reads; the taskbar button's progress through `ITaskbarList3` (`TaskbarManager`).

use super::TaskbarProgress;
use sharex_theme::Rgba8;
use std::cell::RefCell;
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList, TBPF_NOPROGRESS};

/// The user's UI language (`CultureInfo.CurrentUICulture`): the user's locale name, `en` when there is none.
pub fn system_language() -> String {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    // SAFETY: `buf` is writable for the length passed; the call writes at most that many characters.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 {
        return String::from_utf16_lossy(&buf[..n as usize - 1]);
    }
    "en".into()
}

/// The system accent color (`UIColorType.Accent`), or `None` where `UISettings` is unavailable.
pub fn system_accent_color() -> Option<Rgba8> {
    let settings = UISettings::new().ok()?;
    let c = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(Rgba8 { r: c.R, g: c.G, b: c.B, a: c.A })
}

/// Keeps a system color watch alive; dropping it stops the notifications.
pub struct ColorWatch {
    settings: UISettings,
    token: i64,
}

impl Drop for ColorWatch {
    fn drop(&mut self) {
        let _ = self.settings.RemoveColorValuesChanged(self.token);
    }
}

/// Calls `on_change`, on a background thread, when the system's theme or accent color changes
/// (`UISettings.ColorValuesChanged`).
pub fn watch_system_colors(on_change: impl Fn() + Send + 'static) -> Option<ColorWatch> {
    let settings = UISettings::new().ok()?;
    let handler = TypedEventHandler::<UISettings, windows::core::IInspectable>::new(move |_, _| {
        on_change();
        Ok(())
    });
    match settings.ColorValuesChanged(&handler) {
        Ok(token) => Some(ColorWatch { settings, token }),
        Err(e) => {
            log::warn!("cannot watch the system colors: {e}");
            None
        }
    }
}

thread_local! {
    /// The taskbar list, created on first use on the UI thread and kept (`TaskbarManager.TaskbarList`).
    static TASKBAR: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
}

fn create() -> windows::core::Result<ITaskbarList3> {
    // GPUI has initialized COM (`OleInitialize`) on its UI thread, where this runs.
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        taskbar.HrInit()?;
        Ok(taskbar)
    }
}

fn apply(taskbar: &ITaskbarList3, hwnd: HWND, progress: TaskbarProgress) -> windows::core::Result<()> {
    unsafe {
        match progress {
            TaskbarProgress::None => taskbar.SetProgressState(hwnd, TBPF_NOPROGRESS),
            // Setting a value also turns the bar on, in the normal state (`TaskbarProgressBarStatus.Normal`).
            TaskbarProgress::Value(value) => taskbar.SetProgressValue(hwnd, value.min(100), 100),
        }
    }
}

/// `RegisterApplicationRestart("-silent")`: when an installer (Restart Manager) or a restart of Windows closes ShareX,
/// Windows starts it again in the tray. The reference registers when `WM_QUERYENDSESSION` says the session closes
/// the app (`ENDSESSION_CLOSEAPP`); GPUI answers that message itself, so this registers at start, which Windows uses
/// only then. Not after a crash or a hang, which the reference never registered for.
pub fn register_restart_after_update_or_reboot() {
    use windows_sys::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG};
    let args: Vec<u16> = "-silent".encode_utf16().chain(Some(0)).collect();
    // SAFETY: `args` is a NUL-terminated UTF-16 string that outlives the call, which copies it.
    let result = unsafe { RegisterApplicationRestart(args.as_ptr(), RESTART_NO_CRASH | RESTART_NO_HANG) };
    if result < 0 {
        log::warn!("RegisterApplicationRestart failed: 0x{result:08X}");
    }
}

/// Windows takes back the pages of a trimmed working set ([`trim_working_set`]).
pub const TRIMS_WORKING_SET: bool = true;

/// `NativeMethods.TrimMemoryUse` without its garbage collection: `SetProcessWorkingSetSize(-1, -1)` takes the pages
/// ShareX isn't using out of its working set, so Task Manager shows what it uses while it waits in the tray. The pages
/// stay in memory on the standby list and come back without a disk read when they are touched again, unless Windows
/// needed the memory for something else meanwhile.
pub fn trim_working_set() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: the pseudo handle of this process; `usize::MAX` for both sizes is the documented `(SIZE_T)-1`.
    if unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) } == 0 {
        log::debug!("SetProcessWorkingSetSize failed: {}", std::io::Error::last_os_error());
    }
}

/// Whether ShareX shows a window: a visible top-level window of this process that DWM doesn't cloak. The tray icon's
/// message window and the main window hidden in the tray aren't visible.
pub fn has_visible_window() -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> i32 {
        let mut pid = 0u32;
        // SAFETY: `hwnd` comes from `EnumWindows`; `found` is the `bool` below, alive for the enumeration.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != GetCurrentProcessId() || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut cloaked = 0u32;
            let read = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), size_of::<u32>() as u32) == 0;
            if read && cloaked != 0 {
                return 1;
            }
            *(found as *mut bool) = true;
        }
        0
    }

    let mut found = false;
    // SAFETY: `visit` only writes `found`, which outlives the call.
    unsafe { EnumWindows(Some(visit), (&raw mut found) as LPARAM) };
    found
}

/// Sets the progress on the taskbar button of the window with this native handle (`TaskbarManager`).
pub fn set_taskbar_progress(native_handle: isize, progress: TaskbarProgress) {
    if native_handle == 0 {
        return;
    }
    let hwnd = HWND(native_handle as *mut _);
    TASKBAR.with_borrow_mut(|cached| {
        // A call that fails on the kept taskbar list drops it and tries once more with a new one, as `InvokeTaskbar`
        // recreates a stale one.
        let tries = if cached.is_some() { 2 } else { 1 };
        for _ in 0..tries {
            let taskbar = match cached.take().map_or_else(create, Ok) {
                Ok(t) => t,
                Err(e) => {
                    // Said once: without Explorer's taskbar every update fails the same way.
                    static WARNED: std::sync::Once = std::sync::Once::new();
                    WARNED.call_once(|| log::warn!("taskbar progress: {e}"));
                    return;
                }
            };
            match apply(&taskbar, hwnd, progress) {
                Ok(()) => {
                    *cached = Some(taskbar);
                    return;
                }
                Err(e) => log::debug!("taskbar progress: {e}"),
            }
        }
    });
}

/// Every monitor's bounds and work area (without the taskbar) in desktop pixels, as (x, y, width, height)
/// (`Screen.Bounds` and `Screen.WorkingArea`).
pub fn monitor_work_areas() -> Vec<(super::DesktopRect, super::DesktopRect)> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};

    fn rect(r: &RECT) -> (i32, i32, i32, i32) {
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: `data` is the `Vec` passed to `EnumDisplayMonitors` below, alive for the whole call.
        let list = unsafe { &mut *(data as *mut Vec<(super::DesktopRect, super::DesktopRect)>) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            list.push((rect(&info.rcMonitor), rect(&info.rcWork)));
        }
        1
    }
    let mut list = Vec::new();
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut list as *mut _ as LPARAM);
    }
    list
}

/// Moves a popup over `rect` (desktop pixels: x, y, width, height; where it is when `None`) and shows it in front of
/// everything, activated or not, by its native handle. Call it outside GPUI's updates (from a spawned task): GPUI updates the app from inside
/// `SetWindowPos` when a window lands on another monitor (its display changed), which panics while the app is busy
/// with an event. Returns whether it was handled.
pub fn show_popup_at(native_handle: isize, rect: Option<super::DesktopRect>, activate: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindow, SetForegroundWindow, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };
    let h = native_handle as windows_sys::Win32::Foundation::HWND;
    // Called from a task: the window may be gone by then.
    if native_handle == 0 || unsafe { IsWindow(h) } == 0 {
        return false;
    }
    let mut flags = if activate { SWP_SHOWWINDOW } else { SWP_SHOWWINDOW | SWP_NOACTIVATE };
    let (x, y, w, hgt) = rect.unwrap_or_else(|| {
        flags |= SWP_NOMOVE | SWP_NOSIZE;
        (0, 0, 0, 0)
    });
    unsafe {
        SetWindowPos(h, HWND_TOPMOST, x, y, w, hgt, flags);
        if activate {
            SetForegroundWindow(h);
        }
    }
    true
}

/// Where a window that goes over `rect` (desktop pixels) opens: on the display of the monitor that holds most of it,
/// in that display's logical pixels, so the move onto `rect` after it opens stays on that monitor (#416). `None` when
/// the monitors cannot be read.
pub fn window_placement(rect: super::DesktopRect, cx: &gpui::App) -> Option<(gpui::Bounds<gpui::Pixels>, Option<gpui::DisplayId>)> {
    let monitors = sharex_capture::monitors().ok()?;
    let rects: Vec<super::DesktopRect> = monitors.iter().map(|m| (m.bounds.x, m.bounds.y, m.bounds.width as i32, m.bounds.height as i32)).collect();
    let m = &monitors[super::monitor_for_rect(rect, &rects)?];
    let scale = m.scale_factor.max(0.1);
    let size = gpui::size(gpui::px(rect.2 as f32 / scale), gpui::px(rect.3 as f32 / scale));
    Some(crate::actions_toolbar::placement_on(m, (rect.0, rect.1), size, cx))
}

/// What [`show_later`] does to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Hidden,
    Shown,
    /// Shown, and restored when it is minimized (`MainWindowIntegration.Activate`).
    Restored,
}

/// Shows or hides a window by its native handle right after the current app update (#1039). Windows answers
/// `ShowWindow` with messages GPUI handles at once and that update the app: `WM_SHOWWINDOW` draws the window, a
/// window that gets activated reports its modifier keys, and the first `ShowWindow` of a window created hidden sends
/// its `WM_SIZE` and `WM_MOVE`. Inside an update those fail ("RefCell already borrowed"), so GPUI drops that frame, key
/// state, size or move. A window gone by then is left alone.
pub fn show_later(native_handle: isize, how: Visibility, cx: &gpui::App) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW};
    if native_handle == 0 {
        return;
    }
    cx.foreground_executor()
        .spawn(async move {
            let h = native_handle as windows_sys::Win32::Foundation::HWND;
            unsafe {
                if IsWindow(h) == 0 {
                    return;
                }
                match how {
                    Visibility::Hidden => {
                        ShowWindow(h, SW_HIDE);
                    }
                    Visibility::Shown => {
                        ShowWindow(h, SW_SHOW);
                    }
                    Visibility::Restored => {
                        ShowWindow(h, SW_SHOW);
                        if IsIconic(h) != 0 {
                            ShowWindow(h, SW_RESTORE);
                        }
                    }
                }
            }
        })
        .detach();
}

/// The way to move a GPUI window from inside an app update (an `open_window` builder, a window update or an event)
/// (#416): moves it over `rect` (desktop pixels; where it is when `None`) in front of everything, without activating
/// it unless `activate` (top-most, or only in front when not `topmost`), and applies a style change
/// (`SWP_FRAMECHANGED`), right after the update. GPUI's `WM_MOVE` and
/// `WM_SIZE` handlers update the app: inside the update they fail ("RefCell already borrowed"), so GPUI drops the new
/// size and keeps drawing the old one, and on another monitor it aborts ShareX. Even a style change alone resizes the
/// client area, and an activation reports the modifier keys, so nothing here happens before the update is done.
pub fn place_popup(native_handle: isize, rect: Option<super::DesktopRect>, activate: bool, topmost: bool, cx: &gpui::App) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindow, SetForegroundWindow, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if native_handle == 0 {
        return;
    }
    let (x, y, w, hgt, flags) = match rect {
        Some((x, y, w, hgt)) => (x, y, w, hgt, SWP_FRAMECHANGED | SWP_NOACTIVATE),
        None => (0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOACTIVATE),
    };
    cx.foreground_executor()
        .spawn(async move {
            let h = native_handle as windows_sys::Win32::Foundation::HWND;
            unsafe {
                // The window may be gone by then.
                if IsWindow(h) != 0 {
                    SetWindowPos(h, if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST }, x, y, w, hgt, flags);
                    if activate {
                        SetForegroundWindow(h);
                    }
                }
            }
        })
        .detach();
}

/// `ScrollingCaptureRegionWindow`'s `ApplyClickThroughToolWindowStyle` and `ApplyNativeFrameRegion`: the window, `width`
/// by `height` physical pixels, keeps only its outer `border` pixels and lets the pointer through to what is under it,
/// and stays out of Alt+Tab. Done right after the current update, as [`place_popup`] is, which it follows.
pub fn make_frame_only(native_handle: isize, width: i32, height: i32, border: i32, cx: &gpui::App) {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, IsWindow, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT};
    if native_handle == 0 || width <= border * 2 || height <= border * 2 {
        return;
    }
    cx.foreground_executor()
        .spawn(async move {
            let h = native_handle as windows_sys::Win32::Foundation::HWND;
            unsafe {
                if IsWindow(h) == 0 {
                    return;
                }
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
                SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW) as isize);
                let frame = CreateRectRgn(0, 0, width, height);
                let aperture = CreateRectRgn(border, border, width - border, height - border);
                if frame.is_null() || aperture.is_null() {
                    if !frame.is_null() {
                        DeleteObject(frame);
                    }
                    if !aperture.is_null() {
                        DeleteObject(aperture);
                    }
                    return;
                }
                CombineRgn(frame, frame, aperture, RGN_DIFF);
                DeleteObject(aperture);
                // The window owns the region once it is set.
                if SetWindowRgn(h, frame, 1) == 0 {
                    DeleteObject(frame);
                }
            }
        })
        .detach();
}

/// Whether a window is shown (`IsWindowVisible`: not hidden to the tray; a minimized window still is), which GPUI does
/// not report.
pub fn is_visible(native_handle: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    native_handle != 0 && unsafe { IsWindowVisible(native_handle as windows_sys::Win32::Foundation::HWND) } != 0
}

/// Whether a window is minimized (`IsIconic`), which GPUI does not report.
pub fn is_minimized(native_handle: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
    native_handle != 0 && unsafe { IsIconic(native_handle as windows_sys::Win32::Foundation::HWND) } != 0
}

#[path = "editor_placement.rs"]
mod editor_placement;

/// Move a reused capture editor to the floating toolbar's work area (TRANINC ca94d75b0).
pub fn follow_capture_toolbar(editor: isize, toolbar: isize) {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO, MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsWindow, IsZoomed, SetWindowPos, ShowWindow, SW_MAXIMIZE, SW_RESTORE,
        SWP_NOACTIVATE, SWP_NOZORDER,
    };
    if !is_visible(toolbar) || is_minimized(toolbar) { return; }
    let (editor, toolbar) = (editor as HWND, toolbar as HWND);
    // SAFETY: both handles belong to our GPUI windows. The monitor info and frame
    // buffers live through their calls and the move runs on the UI thread.
    unsafe {
        if IsWindow(editor) == 0 { return; }
        let target = MonitorFromWindow(toolbar, MONITOR_DEFAULTTONEAREST);
        if target.is_null() || target == MonitorFromWindow(editor, MONITOR_DEFAULTTONEAREST) { return; }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(target, &mut info) == 0 { return; }
        let area = info.rcWork;
        if is_minimized(editor as isize) { ShowWindow(editor, SW_RESTORE); }
        let maximized = IsZoomed(editor) != 0;
        if maximized { ShowWindow(editor, SW_RESTORE); }
        let mut frame = RECT::default();
        if GetWindowRect(editor, &mut frame) != 0
            && let Some([x, y, w, h]) = editor_placement::placement(
                [frame.left, frame.top, frame.right, frame.bottom],
                [area.left, area.top, area.right, area.bottom],
                GetDpiForWindow(editor), GetDpiForWindow(toolbar),
            )
        {
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            if SetWindowPos(editor, std::ptr::null_mut(), x, y, w, h, flags) != 0 {
                // Crossing the DPI boundary sends WM_DPICHANGED synchronously.
                // GPUI applies Windows' suggested rect, which can scale the
                // requested destination size again. Once on the target screen,
                // use the intended work-area rect at the now-current DPI.
                let mut actual = RECT::default();
                if MonitorFromWindow(editor, MONITOR_DEFAULTTONEAREST) == target
                    && GetWindowRect(editor, &mut actual) != 0
                    && [actual.left, actual.top, actual.right, actual.bottom] != [x, y, x + w, y + h]
                {
                    SetWindowPos(editor, std::ptr::null_mut(), x, y, w, h, flags);
                }
            }
        }
        if maximized { ShowWindow(editor, SW_MAXIMIZE); }
    }
}

/// Brings a window to the front by its native handle (`SetForegroundWindow`), so that GPUI's activation after it, which
/// presses Alt to win the foreground, presses it in this window rather than in the one in front (whose access keys
/// would show). Call it outside GPUI's updates: the activation messages come in synchronously.
pub fn set_foreground(native_handle: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
    let h = native_handle as windows_sys::Win32::Foundation::HWND;
    unsafe {
        if native_handle != 0 && IsWindow(h) != 0 {
            SetForegroundWindow(h);
        }
    }
}

/// The lines GPUI scrolls for one wheel notch: the system's setting (`SPI_GETWHEELSCROLLLINES`, which GPUI multiplies
/// the notches by, "one screen at a time" included), 3 when it cannot be read.
pub fn wheel_lines_per_notch() -> f32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWHEELSCROLLLINES};
    let mut lines: u32 = 0;
    let ok = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &mut lines as *mut u32 as _, 0) } != 0;
    if ok && lines > 0 { lines as f32 } else { 3.0 }
}

/// Whether the taskbar is light (`SystemUsesLightTheme`), which makes the tray's icons black (`TrayIconImage`
/// reads the same value; a missing value counts as light, as there).
pub fn light_taskbar() -> Option<bool> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("SystemUsesLightTheme"));
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut data as *mut u32).cast(), &mut size)
    };
    Some(result != 0 || data != 0)
}

/// Keeps `window` out of screen captures and recordings (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`), as the C#
/// app does for the recording controls while recording natively (`ScreenRecordWindow.ApplyCaptureExclusion`).
pub fn exclude_from_capture(window: &gpui::Window) {
    set_capture_visibility(window, false);
}

pub fn set_capture_visibility(window: &gpui::Window, show: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    let hwnd = sharex_ui::native::native_handle(window);
    let affinity = if show { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
    if unsafe { SetWindowDisplayAffinity(hwnd as _, affinity) } == 0 {
        log::warn!("Could not change capture visibility: {}", std::io::Error::last_os_error());
        return false;
    }
    true
}

// TRANINC `ForegroundWindowTracker.cs`: clicking a button on the floating capture toolbar makes the
// toolbar the foreground window, so "Capture active window" captured the toolbar itself instead of
// the user's app. This WinEvent hook remembers the last visible, non-minimized window of another
// process so the toolbar can restore it before capturing.
mod foreground_tracker {
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Once;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        SetForegroundWindow,
    };

    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    type WinEventProc = unsafe extern "system" fn(
        hook: *mut c_void,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        thread: u32,
        time: u32,
    );

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            hmod_win_event_proc: *mut c_void,
            pfn_win_event_proc: WinEventProc,
            id_process: u32,
            id_thread: u32,
            dw_flags: u32,
        ) -> *mut c_void;
    }

    static STARTED: Once = Once::new();
    static LAST_EXTERNAL: AtomicIsize = AtomicIsize::new(0);

    unsafe fn is_usable(hwnd: HWND) -> bool {
        !hwnd.is_null()
            && unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
    }

    unsafe fn remember(hwnd: HWND) {
        if !unsafe { is_usable(hwnd) } {
            return;
        }
        let mut pid = 0u32;
        if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } != 0
            && pid != unsafe { GetCurrentProcessId() }
        {
            LAST_EXTERNAL.store(hwnd as isize, Ordering::Relaxed);
        }
    }

    unsafe extern "system" fn on_foreground_changed(
        _hook: *mut c_void,
        _event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if id_object == 0 && id_child == 0 {
            unsafe { remember(hwnd) };
        }
    }

    pub fn start() {
        STARTED.call_once(|| unsafe {
            remember(GetForegroundWindow());
            // Out-of-context hook delivers callbacks on this UI thread's message loop and lives
            // for the duration of the process.
            let _ = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                on_foreground_changed,
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        });
    }

    /// Restores the last external foreground window if it is still usable and not already active.
    /// Returns `true` when `SetForegroundWindow` was issued so the caller can wait briefly (~150 ms)
    /// for its title bar to redraw active before capturing.
    pub fn restore_last_external() -> bool {
        let raw = LAST_EXTERNAL.load(Ordering::Relaxed);
        if raw == 0 {
            return false;
        }
        let hwnd = raw as HWND;
        unsafe {
            if !is_usable(hwnd) {
                return false;
            }
            if GetForegroundWindow() == hwnd {
                return false;
            }
            SetForegroundWindow(hwnd) != 0
        }
    }
}

pub fn start_foreground_window_tracker() {
    foreground_tracker::start();
}

pub fn restore_last_external_foreground() -> bool {
    foreground_tracker::restore_last_external()
}
