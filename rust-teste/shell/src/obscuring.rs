use comum::windows::core::w;
use comum::windows::Win32::Foundation::{HWND, RECT};
use comum::windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONULL};
use comum::windows::Win32::UI::WindowsAndMessaging::*;

use crate::{apps, log, shell};

fn area(r: RECT) -> i64 {
    i64::from((r.right - r.left).max(0)) * i64::from((r.bottom - r.top).max(0))
}

fn overlap(a: RECT, b: RECT) -> i64 {
    area(RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) })
}

fn hides_foreground(window: RECT, foreground: RECT, work: RECT) -> bool {
    area(work) > 0 && area(foreground) > 0 && overlap(window, work) * 2 >= area(work) && overlap(window, foreground) * 2 >= area(foreground)
}

fn releasable(style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE) -> bool {
    ex_style.contains(WS_EX_TOPMOST)
        && style.contains(WS_CAPTION)
        && (ex_style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT)).0 == 0
}

fn is_background_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "SequoiaMesa" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

unsafe fn styles(window: HWND) -> (WINDOW_STYLE, WINDOW_EX_STYLE) {
    (WINDOW_STYLE(GetWindowLongW(window, GWL_STYLE) as u32), WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32))
}

unsafe fn process_of(window: HWND) -> u32 {
    let mut pid = 0;
    GetWindowThreadProcessId(window, Some(&mut pid));
    pid
}

unsafe fn pinned_by_user(window: HWND) -> bool {
    !GetPropW(window, w!("AlwaysOnTop_Pinned")).is_invalid()
}

pub fn release() {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid() || shell::nossa(foreground) || apps::is_shell_window(foreground) || IsIconic(foreground).as_bool()
            || !IsWindowVisible(foreground).as_bool() || styles(foreground).1.contains(WS_EX_TOPMOST)
            || is_background_class(&shell::class_name(foreground))
        {
            return;
        }
        let monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut foreground_bounds = RECT::default();
        if monitor.is_invalid() || !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(foreground, &mut foreground_bounds).is_err() {
            return;
        }
        let foreground_pid = process_of(foreground);
        let mut window = GetTopWindow(None).unwrap_or_default();
        while !window.is_invalid() && window != foreground {
            let (style, ex_style) = styles(window);
            if !ex_style.contains(WS_EX_TOPMOST) {
                break;
            }
            let next = GetWindow(window, GW_HWNDNEXT).unwrap_or_default();
            let mut bounds = RECT::default();
            if releasable(style, ex_style)
                && !IsIconic(window).as_bool()
                && GetWindowRect(window, &mut bounds).is_ok()
                && hides_foreground(bounds, foreground_bounds, info.rcWork)
                && process_of(window) != foreground_pid
                && apps::is_app_window(window)
                && !pinned_by_user(window)
                && foreground == GetForegroundWindow()
                && SetWindowPos(window, foreground, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS).is_ok()
            {
                log!("obscuring: released always-on-top '{}' covering '{}'", shell::window_text(window), shell::window_text(foreground));
            }
            window = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 30, right: 1920, bottom: 986 };
    const MAXIMIZED: RECT = RECT { left: -8, top: 22, right: 1928, bottom: 994 };

    #[test]
    fn maximized_pinned_window_hides_the_selected_app() {
        assert!(hides_foreground(MAXIMIZED, MAXIMIZED, WORK));
        assert!(hides_foreground(MAXIMIZED, RECT { left: 400, top: 200, right: 1300, bottom: 800 }, WORK));
        assert!(hides_foreground(RECT { left: 200, top: 100, right: 1700, bottom: 900 }, MAXIMIZED, WORK));
    }

    #[test]
    fn side_panel_and_other_monitor_stay_on_top() {
        assert!(!hides_foreground(RECT { left: 1440, ..WORK }, MAXIMIZED, WORK));
        assert!(!hides_foreground(RECT { left: 1500, top: 700, right: 1900, bottom: 950 }, MAXIMIZED, WORK));
        assert!(!hides_foreground(RECT { left: 1920, right: 3840, ..WORK }, MAXIMIZED, WORK));
        assert!(!hides_foreground(MAXIMIZED, RECT::default(), WORK));
    }

    #[test]
    fn only_regular_topmost_app_windows_are_released() {
        let app = WS_CAPTION | WS_THICKFRAME;
        assert!(releasable(app, WS_EX_TOPMOST));
        assert!(releasable(app, WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP));
        assert!(!releasable(app, WINDOW_EX_STYLE::default()));
        assert!(!releasable(WS_POPUP, WS_EX_TOPMOST));
        for kept in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT] {
            assert!(!releasable(app, WS_EX_TOPMOST | kept));
        }
    }

    #[test]
    fn desktop_and_taskbar_never_push_windows_down() {
        assert!(is_background_class("Progman"));
        assert!(is_background_class("Shell_TrayWnd"));
        assert!(!is_background_class("Chrome_WidgetWin_1"));
    }
}
