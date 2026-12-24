use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

const DEFAULT_MIN_SIZE: usize = 32 * 1024;
const SMALLEST_MIN_SIZE: usize = 64;
const COARSE_SLOTS: usize = 1 << 15;
const FINE_SLOTS: usize = 1 << 18;
const FRAMES: usize = 12;
const TOMBSTONE: usize = 1;
const REPORT_EVERY_SECS: u64 = 20;
const REPORT_ROWS: usize = 400;
const SETTING: &str = "diag_alocacoes=";

#[link(name = "kernel32")]
extern "system" {
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, trace: *mut *mut c_void, hash: *mut u32) -> u16;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

#[derive(Clone, Copy)]
struct Slot {
    ptr: usize,
    size: usize,
    frames: [usize; FRAMES],
}

static TABLE: AtomicPtr<Slot> = AtomicPtr::new(std::ptr::null_mut());
static SLOTS: AtomicUsize = AtomicUsize::new(0);
static MIN_SIZE: AtomicUsize = AtomicUsize::new(usize::MAX);
static LOCKED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static BYPASS: Cell<bool> = const { Cell::new(false) };
}

pub struct Tracer;

struct Guard;
impl Guard {
    fn take() -> Guard {
        while LOCKED.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            std::hint::spin_loop();
        }
        Guard
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        LOCKED.store(false, Ordering::Release);
    }
}

fn large_enough(size: usize) -> bool {
    size >= MIN_SIZE.load(Ordering::Relaxed)
}

fn tracked(size: usize) -> bool {
    large_enough(size) && !BYPASS.try_with(Cell::get).unwrap_or(true)
}

unsafe fn table() -> &'static mut [Slot] {
    std::slice::from_raw_parts_mut(TABLE.load(Ordering::Relaxed), SLOTS.load(Ordering::Relaxed))
}

fn home(ptr: usize, slots: usize) -> usize {
    ((ptr >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) & (slots - 1)
}

unsafe fn insert(ptr: usize, size: usize) {
    if ptr == 0 {
        return;
    }
    let mut frames = [0usize; FRAMES];
    RtlCaptureStackBackTrace(2, FRAMES as u32, frames.as_mut_ptr() as *mut *mut c_void, std::ptr::null_mut());
    let _guard = Guard::take();
    let table = table();
    let slots = table.len();
    let start = home(ptr, slots);
    for step in 0..slots {
        let slot = &mut table[(start + step) & (slots - 1)];
        if slot.ptr == 0 || slot.ptr == TOMBSTONE || slot.ptr == ptr {
            *slot = Slot { ptr, size, frames };
            return;
        }
    }
}

unsafe fn remove(ptr: usize) {
    let _guard = Guard::take();
    let table = table();
    let slots = table.len();
    let start = home(ptr, slots);
    for step in 0..slots {
        let slot = &mut table[(start + step) & (slots - 1)];
        if slot.ptr == 0 {
            return;
        }
        if slot.ptr == ptr {
            slot.ptr = TOMBSTONE;
            return;
        }
    }
}

unsafe impl GlobalAlloc for Tracer {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if tracked(layout.size()) {
            insert(p as usize, layout.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(layout);
        if tracked(layout.size()) {
            insert(p as usize, layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if large_enough(layout.size()) {
            remove(ptr as usize);
        }
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if large_enough(layout.size()) {
            remove(ptr as usize);
        }
        let p = System.realloc(ptr, layout, new_size);
        let kept = if p.is_null() { (ptr, layout.size()) } else { (p, new_size) };
        if tracked(kept.1) {
            insert(kept.0 as usize, kept.1);
        }
        p
    }
}

fn snapshot() -> Vec<Slot> {
    let mut live = Vec::with_capacity(SLOTS.load(Ordering::Relaxed));
    let _guard = Guard::take();
    live.extend(unsafe { table() }.iter().filter(|s| s.ptr > TOMBSTONE).copied());
    live
}

fn report(path: &std::path::Path) {
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let live = snapshot();
    let mut groups: HashMap<[usize; FRAMES], (usize, usize)> = HashMap::new();
    for slot in &live {
        let entry = groups.entry(slot.frames).or_insert((0, 0));
        entry.0 += slot.size;
        entry.1 += 1;
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    let total: usize = live.iter().map(|s| s.size).sum();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "base {base:#x} live {} blocks {:.1} MB (blocks >= {} bytes, {} call sites)",
        live.len(),
        total as f64 / 1048576.0,
        MIN_SIZE.load(Ordering::Relaxed),
        rows.len()
    );
    for (frames, (bytes, count)) in rows.into_iter().take(REPORT_ROWS) {
        let _ = write!(out, "{:.2} MB x{count}:", bytes as f64 / 1048576.0);
        for addr in frames.iter().filter(|a| **a >= base && **a - base < 0x400_0000) {
            let _ = write!(out, " {:x}", addr - base);
        }
        out.push('\n');
    }
    let _ = std::fs::write(path, out);
}

fn requested_min_size(settings: &str) -> Option<usize> {
    let value = settings.lines().find_map(|l| l.trim().strip_prefix(SETTING))?.trim();
    match value.parse::<usize>().ok()? {
        0 => None,
        1 => Some(DEFAULT_MIN_SIZE),
        bytes => Some(bytes.max(SMALLEST_MIN_SIZE)),
    }
}

pub fn init() {
    let Ok(appdata) = std::env::var("APPDATA") else { return };
    let Ok(settings) = std::fs::read_to_string(format!("{appdata}\\Shell\\ajustes.txt")) else { return };
    let Some(min_size) = requested_min_size(&settings) else { return };
    let slots = if min_size < DEFAULT_MIN_SIZE { FINE_SLOTS } else { COARSE_SLOTS };
    let Ok(layout) = Layout::array::<Slot>(slots) else { return };
    let memory = unsafe { System.alloc_zeroed(layout) } as *mut Slot;
    if memory.is_null() {
        return;
    }
    TABLE.store(memory, Ordering::Relaxed);
    SLOTS.store(slots, Ordering::Relaxed);
    MIN_SIZE.store(min_size, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("wacos-alloc-{}.txt", std::process::id()));
    std::thread::spawn(move || {
        let _ = BYPASS.try_with(|b| b.set(true));
        loop {
            std::thread::sleep(std::time::Duration::from_secs(REPORT_EVERY_SECS));
            report(&path);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_selects_threshold() {
        assert_eq!(requested_min_size("a=1\ndiag_alocacoes=1\n"), Some(DEFAULT_MIN_SIZE));
        assert_eq!(requested_min_size("diag_alocacoes=512"), Some(512));
        assert_eq!(requested_min_size("diag_alocacoes=8"), Some(SMALLEST_MIN_SIZE));
        assert_eq!(requested_min_size("diag_alocacoes=0"), None);
        assert_eq!(requested_min_size("other=1"), None);
    }
}
