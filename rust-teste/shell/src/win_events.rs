use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use comum::windows::core::w;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use comum::windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use comum::windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use comum::windows::Win32::UI::WindowsAndMessaging::*;

use crate::log;

pub type Callback = unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32);

const WM_SYNC: u32 = WM_APP + 1;
const WM_DELIVER: u32 = WM_APP + 2;
const RESUME_TIMER: usize = 1;
const RESUME_MS: u32 = 10;
const SLICE: Duration = Duration::from_millis(8);
const READY_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Source {
    event: u32,
    pid: u32,
    skip_own: bool,
}

#[derive(Clone, Copy)]
struct Listener {
    id: isize,
    min: u32,
    max: u32,
    pid: u32,
    skip_own: bool,
    callback: Callback,
}

impl Listener {
    fn sources(&self) -> impl Iterator<Item = Source> {
        let (pid, skip_own) = (self.pid, self.skip_own);
        (self.min..=self.max).map(move |event| Source { event, pid, skip_own })
    }

    fn wants(&self, source: Source) -> bool {
        self.pid == source.pid && self.skip_own == source.skip_own && (self.min..=self.max).contains(&source.event)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Event {
    source: Source,
    hwnd: isize,
    object: i32,
    child: i32,
    thread: u32,
    time: u32,
}

struct Registry {
    listeners: Vec<Listener>,
    last_id: isize,
    generation: u64,
    applied: u64,
    hub_started: bool,
    hub_thread: u32,
    window: isize,
}

impl Registry {
    const fn new() -> Self {
        Self { listeners: Vec::new(), last_id: 0, generation: 0, applied: 0, hub_started: false, hub_thread: 0, window: 0 }
    }

    fn add(&mut self, min: u32, max: u32, callback: Callback, pid: u32, skip_own: bool) -> (isize, bool) {
        self.last_id += 1;
        let listener = Listener { id: self.last_id, min, max, pid, skip_own, callback };
        let needs_hook = listener.sources().any(|source| !self.listeners.iter().any(|l| l.wants(source)));
        self.listeners.push(listener);
        if needs_hook {
            self.generation += 1;
        }
        (listener.id, needs_hook)
    }

    fn remove(&mut self, id: isize) -> bool {
        let before = self.listeners.len();
        self.listeners.retain(|l| l.id != id);
        let removed = self.listeners.len() != before;
        if removed {
            self.generation += 1;
        }
        removed
    }

    fn sources(&self) -> HashSet<Source> {
        self.listeners.iter().flat_map(Listener::sources).collect()
    }
}

#[derive(Default)]
struct Pending {
    events: VecDeque<Event>,
    moved: Option<HashSet<(Source, isize)>>,
    scheduled: bool,
    resting: bool,
}

impl Pending {
    const fn new() -> Self {
        Self { events: VecDeque::new(), moved: None, scheduled: false, resting: false }
    }

    fn push(&mut self, event: Event) -> bool {
        if event.source.event == EVENT_OBJECT_LOCATIONCHANGE && !self.moved.get_or_insert_with(HashSet::new).insert((event.source, event.hwnd)) {
            return false;
        }
        self.events.push_back(event);
        !std::mem::replace(&mut self.scheduled, true)
    }

    fn pop(&mut self) -> Option<Event> {
        let event = self.events.pop_front()?;
        if event.source.event == EVENT_OBJECT_LOCATIONCHANGE {
            if let Some(moved) = self.moved.as_mut() {
                moved.remove(&(event.source, event.hwnd));
            }
        }
        Some(event)
    }

    fn rest(&mut self) -> bool {
        if self.events.is_empty() || self.resting {
            return false;
        }
        self.scheduled = true;
        self.resting = true;
        true
    }
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry::new());
static READY: Condvar = Condvar::new();
static PENDING: Mutex<Pending> = Mutex::new(Pending::new());

thread_local! {
    static HOOK_SOURCES: RefCell<HashMap<isize, Source>> = RefCell::new(HashMap::new());
}

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

fn pending() -> MutexGuard<'static, Pending> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set(min: u32, max: u32, callback: Callback, pid: u32, flags: u32) -> HWINEVENTHOOK {
    ensure_window();
    let (id, needs_hook, generation, hub_thread, start_hub) = {
        let mut r = registry();
        let (id, needs_hook) = r.add(min, max, callback, pid, flags & WINEVENT_SKIPOWNPROCESS != 0);
        let start_hub = !std::mem::replace(&mut r.hub_started, true);
        (id, needs_hook, r.generation, r.hub_thread, start_hub)
    };
    if start_hub && std::thread::Builder::new().name("win-events".into()).spawn(hub).is_err() {
        registry().hub_started = false;
        log!("win events: the listener thread did not start");
        return HWINEVENTHOOK(id as *mut _);
    }
    if needs_hook {
        wake_hub(hub_thread);
        let waited = READY.wait_timeout_while(registry(), READY_TIMEOUT, |r| r.applied < generation);
        if waited.map(|(_, t)| t.timed_out()).unwrap_or(false) {
            log!("win events: 0x{min:X}-0x{max:X} still starting after {} ms", READY_TIMEOUT.as_millis());
        }
    }
    HWINEVENTHOOK(id as *mut _)
}

pub fn unset(hook: HWINEVENTHOOK) {
    let hub_thread = {
        let mut r = registry();
        if !r.remove(hook.0 as isize) {
            return;
        }
        r.hub_thread
    };
    wake_hub(hub_thread);
}

fn wake_hub(thread: u32) {
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_SYNC, WPARAM(0), LPARAM(0));
        }
    }
}

fn ensure_window() {
    if registry().window != 0 {
        return;
    }
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).map(|m| m.into()).unwrap_or_default();
        let class = w!("WacOSWinEvents");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: class, ..Default::default() });
        match CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, instance, None) {
            Ok(h) => registry().window = h.0 as isize,
            Err(e) => log!("win events: the delivery window was not created ({e})"),
        }
    }
}

fn needs_whole_window(event: u32) -> bool {
    matches!(event, EVENT_OBJECT_CREATE..=EVENT_OBJECT_REORDER | EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_UNCLOAKED)
}

fn is_relevant(event: u32, hwnd: isize, object: i32, child: i32) -> bool {
    !needs_whole_window(event) || (hwnd != 0 && object == OBJID_WINDOW.0 && child == CHILDID_SELF as i32)
}

fn ignores_children(event: u32) -> bool {
    matches!(event, EVENT_OBJECT_CREATE | EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_REORDER | EVENT_OBJECT_LOCATIONCHANGE)
}

unsafe fn is_core_window(h: HWND) -> bool {
    let mut name = [0u16; 32];
    let n = GetClassNameW(h, &mut name).max(0) as usize;
    String::from_utf16_lossy(&name[..n]) == "Windows.UI.Core.CoreWindow"
}

unsafe fn is_unwanted_child(event: u32, h: HWND) -> bool {
    ignores_children(event) && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CHILD.0 != 0 && !(event == EVENT_OBJECT_SHOW && is_core_window(h))
}

unsafe extern "system" fn receive(hook: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, thread: u32, time: u32) {
    if !is_relevant(event, h.0 as isize, object, child) || is_unwanted_child(event, h) {
        return;
    }
    let Some(source) = HOOK_SOURCES.with(|m| m.borrow().get(&(hook.0 as isize)).copied()) else { return };
    if pending().push(Event { source, hwnd: h.0 as isize, object, child, thread, time }) {
        let window = HWND(registry().window as *mut _);
        if window.0.is_null() || PostMessageW(window, WM_DELIVER, WPARAM(0), LPARAM(0)).is_err() {
            pending().scheduled = false;
        }
    }
}

fn hub() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        registry().hub_thread = GetCurrentThreadId();
        let mut hooks = HashMap::new();
        sync(&mut hooks);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.hwnd.0.is_null() && msg.message == WM_SYNC {
                sync(&mut hooks);
            } else {
                DispatchMessageW(&msg);
            }
        }
    }
}

unsafe fn sync(hooks: &mut HashMap<Source, HWINEVENTHOOK>) {
    let (wanted, generation) = {
        let r = registry();
        (r.sources(), r.generation)
    };
    hooks.retain(|source, hook| {
        let keep = wanted.contains(source);
        if !keep {
            let _ = UnhookWinEvent(*hook);
            HOOK_SOURCES.with(|m| m.borrow_mut().remove(&(hook.0 as isize)));
        }
        keep
    });
    for source in wanted {
        if hooks.contains_key(&source) {
            continue;
        }
        let flags = WINEVENT_OUTOFCONTEXT | if source.skip_own { WINEVENT_SKIPOWNPROCESS } else { 0 };
        let hook = SetWinEventHook(source.event, source.event, None, Some(receive), source.pid, 0, flags);
        if hook.is_invalid() {
            log!("win events: the hook for 0x{:X} (pid {}) was refused", source.event, source.pid);
            continue;
        }
        HOOK_SOURCES.with(|m| m.borrow_mut().insert(hook.0 as isize, source));
        hooks.insert(source, hook);
    }
    registry().applied = generation;
    READY.notify_all();
}

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_DELIVER => {
            if !pending().resting {
                deliver(h);
            }
            LRESULT(0)
        }
        WM_TIMER if w.0 == RESUME_TIMER => {
            let _ = KillTimer(h, RESUME_TIMER);
            pending().resting = false;
            deliver(h);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe fn deliver(window: HWND) {
    pending().scheduled = false;
    let started = Instant::now();
    while started.elapsed() < SLICE {
        let next = pending().pop();
        let Some(event) = next else { return };
        dispatch(&event);
    }
    if pending().rest() && SetTimer(window, RESUME_TIMER, RESUME_MS, None) == 0 {
        pending().resting = false;
        let _ = PostMessageW(window, WM_DELIVER, WPARAM(0), LPARAM(0));
    }
}

unsafe fn dispatch(event: &Event) {
    let ids: Vec<isize> = registry().listeners.iter().filter(|l| l.wants(event.source)).map(|l| l.id).collect();
    for id in ids {
        let callback = registry().listeners.iter().find(|l| l.id == id).map(|l| l.callback);
        if let Some(callback) = callback {
            callback(HWINEVENTHOOK(id as *mut _), event.source.event, HWND(event.hwnd as *mut _), event.object, event.child, event.thread, event.time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    unsafe extern "system" fn ignore(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {}

    fn source(event: u32) -> Source {
        Source { event, pid: 0, skip_own: true }
    }

    fn event(kind: u32, hwnd: isize) -> Event {
        Event { source: source(kind), hwnd, object: OBJID_WINDOW.0, child: 0, thread: 0, time: 0 }
    }

    #[test]
    fn many_listeners_share_one_hook_per_event() {
        let mut r = Registry::new();
        assert!(r.add(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, ignore, 0, true).1);
        assert!(!r.add(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ignore, 0, true).1);
        assert!(r.add(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, ignore, 0, true).1);
        assert_eq!(r.sources().len(), 4);
        assert!(r.add(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ignore, 42, true).1);
        assert!(r.add(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ignore, 0, false).1);
        assert_eq!(r.sources().len(), 6);
    }

    #[test]
    fn a_hook_stays_while_another_listener_needs_it() {
        let mut r = Registry::new();
        let (first, _) = r.add(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ignore, 0, true);
        let (second, _) = r.add(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ignore, 0, true);
        assert!(r.remove(first));
        assert!(!r.remove(first));
        assert!(r.sources().contains(&source(EVENT_OBJECT_SHOW)));
        assert!(r.remove(second));
        assert!(r.sources().is_empty());
    }

    #[test]
    fn cursor_and_scrollbar_changes_never_reach_the_interface() {
        assert!(!is_relevant(EVENT_OBJECT_LOCATIONCHANGE, 0, OBJID_CURSOR.0, 0));
        assert!(!is_relevant(EVENT_OBJECT_SHOW, 7, OBJID_VSCROLL.0, 0));
        assert!(!is_relevant(EVENT_OBJECT_SHOW, 7, OBJID_WINDOW.0, 3));
        assert!(is_relevant(EVENT_OBJECT_SHOW, 7, OBJID_WINDOW.0, 0));
    }

    #[test]
    fn menu_focus_and_foreground_pass_untouched() {
        assert!(is_relevant(EVENT_OBJECT_FOCUS, 7, OBJID_CLIENT.0, 4));
        assert!(is_relevant(EVENT_SYSTEM_MENUPOPUPSTART, 7, OBJID_CLIENT.0, 0));
        assert!(is_relevant(EVENT_SYSTEM_FOREGROUND, 7, OBJID_WINDOW.0, 0));
        assert!(!ignores_children(EVENT_OBJECT_FOCUS));
        assert!(!ignores_children(EVENT_OBJECT_DESTROY));
    }

    #[test]
    fn repeated_moves_of_a_window_collapse_into_one() {
        let mut p = Pending::new();
        assert!(p.push(event(EVENT_OBJECT_LOCATIONCHANGE, 1)));
        assert!(!p.push(event(EVENT_OBJECT_LOCATIONCHANGE, 1)));
        assert!(!p.push(event(EVENT_OBJECT_LOCATIONCHANGE, 2)));
        assert_eq!(p.events.len(), 2);
        assert_eq!(p.pop().unwrap().hwnd, 1);
        p.push(event(EVENT_OBJECT_LOCATIONCHANGE, 1));
        assert_eq!(p.events.len(), 2);
    }

    #[test]
    fn shows_and_hides_keep_their_order() {
        let mut p = Pending::new();
        for kind in [EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW] {
            p.push(event(kind, 1));
        }
        let order: Vec<u32> = std::iter::from_fn(|| p.pop()).map(|e| e.source.event).collect();
        assert_eq!(order, [EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_OBJECT_SHOW]);
    }

    #[test]
    fn a_long_backlog_rests_once_so_input_can_run() {
        let mut p = Pending::new();
        assert!(!p.rest());
        p.push(event(EVENT_OBJECT_SHOW, 1));
        p.scheduled = false;
        assert!(p.rest());
        assert!(!p.rest());
        assert!(!p.push(event(EVENT_OBJECT_SHOW, 2)));
    }

    static SHOWN: AtomicU32 = AtomicU32::new(0);
    static SHOWN_TWICE: AtomicU32 = AtomicU32::new(0);
    static TARGET: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    unsafe extern "system" fn count_first(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
        if h.0 as isize == TARGET.load(SeqCst) {
            SHOWN.fetch_add(1, SeqCst);
        }
    }

    unsafe extern "system" fn count_second(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
        if h.0 as isize == TARGET.load(SeqCst) {
            SHOWN_TWICE.fetch_add(1, SeqCst);
        }
    }

    unsafe fn pump(until: impl Fn() -> bool) {
        let started = Instant::now();
        let mut msg = MSG::default();
        while !until() && started.elapsed() < Duration::from_secs(3) {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_real_window_reaches_every_listener_until_it_is_removed() {
        unsafe {
            let pid = std::process::id();
            let first = set(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, count_first, pid, WINEVENT_OUTOFCONTEXT);
            let second = set(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, count_second, pid, WINEVENT_OUTOFCONTEXT);
            let window = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, -32000, -32000, 10, 10, None, None, None, None).unwrap();
            TARGET.store(window.0 as isize, SeqCst);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            pump(|| SHOWN.load(SeqCst) == 1 && SHOWN_TWICE.load(SeqCst) >= 1);
            assert_eq!(SHOWN.load(SeqCst), 1);
            let before = SHOWN_TWICE.load(SeqCst);
            assert!(before >= 1);
            unset(first);
            let _ = ShowWindow(window, SW_HIDE);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            pump(|| SHOWN_TWICE.load(SeqCst) > before);
            assert!(SHOWN_TWICE.load(SeqCst) > before);
            assert_eq!(SHOWN.load(SeqCst), 1);
            unset(second);
            let _ = DestroyWindow(window);
        }
    }
}
