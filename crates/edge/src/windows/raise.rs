//! Bringing an Edge window forward for Max to see, without taking the
//! keyboard from what he is typing into.

use std::time::Duration;

use ::windows::Win32::Foundation::{HWND, LPARAM};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FLASHW_ALL, FLASHW_TIMERNOFG, FLASHWINFO, FlashWindowEx, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow,
    ShowWindow,
};
use ::windows::core::BOOL;

use super::{allow, build};

/// Max is typing or pointing if he used the keyboard or mouse this
/// recently: the window then only flashes on the taskbar, so his keys
/// never land in Edge.
const BUSY: Duration = Duration::from_secs(10);

/// Raise the visible Edge window whose title starts with `title`.
pub fn raise(title: &str) -> String {
    if title.is_empty() {
        return "did not raise a window for a tab with no title".into();
    }
    let Some(window) = edge_window(title) else {
        return format!("found no Edge window titled {title:?} to raise");
    };
    let before = allow::foreground();
    let idle = build::idle();
    if idle < BUSY {
        flash(window);
        return format!(
            "flashed the Edge window of {title:?}, since Max used his keyboard or mouse {}s ago; \
             foreground stays {before}",
            idle.as_secs()
        );
    }
    // SAFETY: plain calls on a window handle; a stale one only fails them.
    // Windows moves the foreground only for the process that had the last
    // input, so the keeper first sends a mouse move of no distance.
    let raised = unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let still = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: MOUSEEVENTF_MOVE,
                    ..Default::default()
                },
            },
        };
        SendInput(&[still], size_of::<INPUT>() as i32);
        SetForegroundWindow(window).as_bool()
    };
    if !raised {
        flash(window);
    }
    format!(
        "{} the Edge window of {title:?}; foreground was {before}, now {}",
        if raised {
            "raised"
        } else {
            "Windows refused to raise, so flashed,"
        },
        allow::foreground()
    )
}

fn flash(window: HWND) {
    let info = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd: window,
        dwFlags: FLASHW_ALL | FLASHW_TIMERNOFG,
        uCount: 0,
        dwTimeout: 0,
    };
    // SAFETY: `info` is a valid FLASHWINFO with its size set.
    let _ = unsafe { FlashWindowEx(&info) };
}

/// The first visible top-level window of msedge.exe whose title starts
/// with `title`: Edge titles a window by its active tab.
fn edge_window(title: &str) -> Option<HWND> {
    struct Search<'a> {
        title: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the `Search` passed below, alive for the call.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut buffer = [0u16; 512];
        let mut pid = 0;
        // SAFETY: the buffer and `pid` outlive the calls.
        let (visible, len) = unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            (
                IsWindowVisible(window).as_bool(),
                GetWindowTextW(window, &mut buffer),
            )
        };
        let text = String::from_utf16_lossy(&buffer[..len.max(0) as usize]);
        let edge = allow::exe(pid).is_some_and(|exe| exe.to_lowercase().ends_with("msedge.exe"));
        if visible && edge && text.starts_with(search.title) {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut search = Search { title, found: None };
    // SAFETY: `search` outlives the enumeration, which is synchronous.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}
