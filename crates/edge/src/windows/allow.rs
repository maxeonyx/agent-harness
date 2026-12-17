//! Clicking Allow on Edge's "Allow remote debugging?" for the keeper's own
//! connection, through UI Automation.
//!
//! The keeper calls [`click_allow`] only while its own connection waits for
//! the answer, so it approves no one else's. It looks only at Edge's own
//! windows, and only at one whose name says remote debugging. If
//! it can't click, it says why and gives the UI Automation tree of Edge's
//! windows for the log, and does not try again: Max can still click.

use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{CloseHandle, HWND};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use ::windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use ::windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationTreeWalker, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_DocumentControlTypeId, UIA_InvokePatternId,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
};
use ::windows::core::PWSTR;

use super::failed;

/// Why Allow was not clicked: what the clicker saw, for
/// [`Unavailable::AwaitingAllow`](crate::Unavailable::AwaitingAllow), and
/// the UI Automation tree of Edge's windows, for the keeper's log.
#[derive(Debug)]
pub struct NotClicked {
    pub why: String,
    pub tree: String,
}

/// How often to look again for the dialog while the connection waits.
const LOOK_EVERY: Duration = Duration::from_millis(150);

/// Waits up to `within` for Edge's remote debugging dialog and clicks its
/// Allow. Returns the dialog's name once clicked.
pub fn click_allow(within: Duration) -> Result<String, NotClicked> {
    let plain = |why: String| NotClicked {
        why,
        tree: String::new(),
    };
    // SAFETY: COM on this thread, for the calls below; a thread that has it
    // already keeps what it had.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: as above.
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| plain(failed("starting UI Automation", e)))?;
    // SAFETY: plain COM calls on a live object.
    let walker = unsafe { uia.ControlViewWalker() }
        .map_err(|e| plain(failed("UI Automation's tree walker", e)))?;
    let deadline = Instant::now() + within;
    loop {
        let windows = edge_windows(&uia, &walker).map_err(plain)?;
        // The dialog is a window of its own, which UI Automation shows
        // inside the browser window it belongs to, beside its root view.
        let dialog = windows.iter().find_map(|w| {
            find(&walker, w, 3, &|e| {
                class(e) == "Chrome_WidgetWin_1" && about_debugging(&name(e))
            })
        });
        if let Some(dialog) = dialog {
            let title = name(&dialog);
            let allow = find(&walker, &dialog, 12, &|e| {
                kind(e) == UIA_ButtonControlTypeId && name(e).eq_ignore_ascii_case("allow")
            });
            return match allow {
                Some(allow) => invoke(&allow).map(|()| title).map_err(|why| NotClicked {
                    why,
                    tree: tree(&walker, &windows),
                }),
                None => Err(NotClicked {
                    why: format!("Edge's dialog \"{title}\" has no Allow button I can see"),
                    tree: tree(&walker, &windows),
                }),
            };
        }
        if Instant::now() >= deadline {
            return Err(NotClicked {
                why: format!(
                    "no remote debugging dialog appeared in Edge within {}s",
                    within.as_secs()
                ),
                tree: tree(&walker, &windows),
            });
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

fn about_debugging(name: &str) -> bool {
    name.to_lowercase().contains("remote debugging")
}

/// The top-level windows of Edge's processes.
fn edge_windows(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
) -> Result<Vec<IUIAutomationElement>, String> {
    // SAFETY: plain COM calls on live objects.
    let root =
        unsafe { uia.GetRootElement() }.map_err(|e| failed("the desktop's UI element", e))?;
    let mut found = Vec::new();
    let mut next = unsafe { walker.GetFirstChildElement(&root) }.ok();
    while let Some(window) = next {
        // SAFETY: as above.
        let pid = unsafe { window.CurrentProcessId() }.unwrap_or(0);
        next = unsafe { walker.GetNextSiblingElement(&window) }.ok();
        if is_edge(pid as u32) {
            found.push(window);
        }
    }
    Ok(found)
}

fn is_edge(pid: u32) -> bool {
    exe(pid).is_some_and(|exe| exe.to_lowercase().ends_with(r"\msedge.exe"))
}

/// The executable process `pid` runs.
pub fn exe(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed below; the buffer outlives the call.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        named.ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// The first element under `element`, at most `depth` levels down and
/// outside web pages, that is `wanted`.
fn find(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    depth: usize,
    wanted: &dyn Fn(&IUIAutomationElement) -> bool,
) -> Option<IUIAutomationElement> {
    if depth == 0 {
        return None;
    }
    children(walker, element).into_iter().find_map(|child| {
        if wanted(&child) {
            Some(child)
        } else if kind(&child) == UIA_DocumentControlTypeId {
            None
        } else {
            find(walker, &child, depth - 1, wanted)
        }
    })
}

fn kind(element: &IUIAutomationElement) -> UIA_CONTROLTYPE_ID {
    // SAFETY: a plain COM call on a live object.
    unsafe { element.CurrentControlType() }.unwrap_or_default()
}

fn class(element: &IUIAutomationElement) -> String {
    // SAFETY: a plain COM call on a live object.
    unsafe { element.CurrentClassName() }
        .map(|n| n.to_string())
        .unwrap_or_default()
}

fn invoke(button: &IUIAutomationElement) -> Result<(), String> {
    // SAFETY: plain COM calls on a live object.
    unsafe {
        button
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .and_then(|pattern| pattern.Invoke())
    }
    .map_err(|e| failed("clicking Allow", e))
}

fn children(
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
) -> Vec<IUIAutomationElement> {
    let mut found = Vec::new();
    // SAFETY: plain COM calls on live objects.
    let mut next = unsafe { walker.GetFirstChildElement(element) }.ok();
    while let Some(child) = next {
        next = unsafe { walker.GetNextSiblingElement(&child) }.ok();
        found.push(child);
    }
    found
}

fn name(element: &IUIAutomationElement) -> String {
    // SAFETY: a plain COM call on a live object.
    unsafe { element.CurrentName() }
        .map(|n| n.to_string())
        .unwrap_or_default()
}

/// Edge's windows as indented lines of control type, name, class and
/// automation id, leaving out the inside of web pages.
fn tree(walker: &IUIAutomationTreeWalker, windows: &[IUIAutomationElement]) -> String {
    fn walk(
        walker: &IUIAutomationTreeWalker,
        element: &IUIAutomationElement,
        depth: usize,
        out: &mut String,
    ) {
        // SAFETY: a plain COM call on a live object.
        let id = unsafe { element.CurrentAutomationId() }
            .map(|s| s.to_string())
            .unwrap_or_default();
        out.push_str(&format!(
            "{:indent$}{} {:?} class={:?} id={id:?}\n",
            "",
            kind(element).0,
            name(element),
            class(element),
            indent = depth * 2
        ));
        if depth < 10 && kind(element) != UIA_DocumentControlTypeId {
            for child in children(walker, element) {
                walk(walker, &child, depth + 1, out);
            }
        }
    }
    let mut out = format!("foreground window: {}\n", foreground());
    for window in windows {
        walk(walker, window, 0, &mut out);
    }
    out
}

/// The window that has keyboard focus: its title and its executable.
pub fn foreground() -> String {
    let mut buffer = [0u16; 512];
    let mut pid = 0;
    // SAFETY: the buffer and `pid` outlive the calls.
    let len = unsafe {
        let window: HWND = GetForegroundWindow();
        GetWindowThreadProcessId(window, Some(&mut pid));
        GetWindowTextW(window, &mut buffer)
    };
    format!(
        "{:?} ({})",
        String::from_utf16_lossy(&buffer[..len.max(0) as usize]),
        exe(pid).unwrap_or_default()
    )
}
