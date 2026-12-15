use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;

use comum::windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use comum::windows::Win32::System::DataExchange::COPYDATASTRUCT;
use comum::windows::Win32::UI::WindowsAndMessaging::{CopyIcon, DestroyIcon, SendMessageTimeoutW, HICON, SMTO_ABORTIFHUNG, WM_COPYDATA};

const FLAGS_OFFSET: usize = 8 + 12;
const ICON_OFFSET: usize = 8 + 20;
const MESSAGE_OFFSET: usize = 4;
const NIF_ICON_FLAG: u32 = 2;
const NIM_MODIFY_MESSAGE: u32 = 1;
const NIM_DELETE_MESSAGE: u32 = 2;
const MAX_WAITING: usize = 64;
const EXPLORER_TIMEOUT_MS: u32 = 3000;

static WAITING: AtomicUsize = AtomicUsize::new(0);

struct Update {
    explorer: isize,
    sender: usize,
    kind: usize,
    data: Vec<u8>,
    icon: Option<isize>,
}

fn field(data: &[u8], offset: usize) -> u32 {
    data.get(offset..offset + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn own_icon(data: &mut [u8], copy: impl Fn(isize) -> Option<isize>) -> Option<isize> {
    let icon = field(data, ICON_OFFSET);
    if icon == 0 || field(data, FLAGS_OFFSET) & NIF_ICON_FLAG == 0 {
        return None;
    }
    let owned = copy(icon as isize)?;
    data[ICON_OFFSET..ICON_OFFSET + 4].copy_from_slice(&(owned as u32).to_le_bytes());
    Some(owned)
}

fn can_skip(data: &[u8], waiting: usize) -> bool {
    waiting >= MAX_WAITING && field(data, MESSAGE_OFFSET) == NIM_MODIFY_MESSAGE
}

pub fn accepted(known: bool, message: u32) -> bool {
    known || message == NIM_DELETE_MESSAGE
}

fn updates() -> &'static Sender<Update> {
    static UPDATES: OnceLock<Sender<Update>> = OnceLock::new();
    UPDATES.get_or_init(|| {
        let (sender, receiver) = channel::<Update>();
        std::thread::spawn(move || {
            for update in receiver {
                unsafe { deliver(&update) };
                WAITING.fetch_sub(1, Ordering::AcqRel);
            }
        });
        sender
    })
}

unsafe fn deliver(update: &Update) {
    let message = COPYDATASTRUCT { dwData: update.kind, cbData: update.data.len() as u32, lpData: update.data.as_ptr() as *mut c_void };
    let _ = SendMessageTimeoutW(HWND(update.explorer as *mut _), WM_COPYDATA, WPARAM(update.sender), LPARAM(&message as *const _ as isize), SMTO_ABORTIFHUNG, EXPLORER_TIMEOUT_MS, None);
    if let Some(icon) = update.icon {
        let _ = DestroyIcon(HICON(icon as *mut _));
    }
}

pub unsafe fn queue(explorer: HWND, sender: WPARAM, message: &COPYDATASTRUCT) {
    if explorer.0.is_null() || message.lpData.is_null() {
        return;
    }
    let mut data = std::slice::from_raw_parts(message.lpData as *const u8, message.cbData as usize).to_vec();
    if can_skip(&data, WAITING.load(Ordering::Acquire)) {
        return;
    }
    let icon = own_icon(&mut data, |icon| CopyIcon(HICON(icon as *mut _)).ok().map(|c| c.0 as isize));
    WAITING.fetch_add(1, Ordering::AcqRel);
    let _ = updates().send(Update { explorer: explorer.0 as isize, sender: sender.0, kind: message.dwData, data, icon });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(flags: u32, icon: u32) -> Vec<u8> {
        let mut data = vec![0u8; 64];
        data[FLAGS_OFFSET..FLAGS_OFFSET + 4].copy_from_slice(&flags.to_le_bytes());
        data[ICON_OFFSET..ICON_OFFSET + 4].copy_from_slice(&icon.to_le_bytes());
        data
    }

    #[test]
    fn the_forwarded_icon_belongs_to_the_shell() {
        let mut data = record(NIF_ICON_FLAG | 4, 77);
        assert_eq!(own_icon(&mut data, |icon| Some(icon + 1)), Some(78));
        assert_eq!(field(&data, ICON_OFFSET), 78);
    }

    #[test]
    fn updates_without_an_icon_stay_as_they_came() {
        for (flags, icon) in [(4, 77), (NIF_ICON_FLAG, 0)] {
            let mut data = record(flags, icon);
            let before = data.clone();
            assert_eq!(own_icon(&mut data, |_| Some(1)), None);
            assert_eq!(data, before);
        }
        assert_eq!(own_icon(&mut [0u8; 12], |_| Some(1)), None);
    }

    #[test]
    fn only_repeated_changes_are_dropped_when_explorer_is_slow() {
        let mut data = record(0, 0);
        data[MESSAGE_OFFSET] = 1;
        assert!(!can_skip(&data, MAX_WAITING - 1));
        assert!(can_skip(&data, MAX_WAITING));
        for kept in [0, 2, 4] {
            data[MESSAGE_OFFSET] = kept;
            assert!(!can_skip(&data, MAX_WAITING * 2));
        }
    }

    #[test]
    fn removing_an_unknown_icon_succeeds_and_changing_one_asks_for_it_again() {
        assert!(accepted(false, NIM_DELETE_MESSAGE));
        assert!(!accepted(false, NIM_MODIFY_MESSAGE));
        assert!(!accepted(false, 4));
        for message in 0..=4 {
            assert!(accepted(true, message));
        }
    }

    #[test]
    fn an_icon_that_cannot_be_copied_is_left_alone() {
        let mut data = record(NIF_ICON_FLAG, 77);
        assert_eq!(own_icon(&mut data, |_| None), None);
        assert_eq!(field(&data, ICON_OFFSET), 77);
    }
}
