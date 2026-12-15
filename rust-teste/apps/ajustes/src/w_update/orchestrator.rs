use std::sync::mpsc;
use std::time::{Duration, Instant};
use comum::windows::core::{HSTRING, HRESULT};
use comum::windows::Foundation::TypedEventHandler;
use comum::windows::Management::Update::{WindowsUpdateManager, WindowsUpdateScanCompletedEventArgs};
use comum::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

#[derive(Clone)]
pub(super) struct Update {
    pub title: String,
    pub id: String,
    pub action: String,
}

pub(super) struct Snapshot {
    pub scanning: bool,
    pub working: bool,
    pub updates: Vec<Update>,
}

fn read(manager: &WindowsUpdateManager) -> comum::windows::core::Result<Snapshot> {
    let updates = manager.GetApplicableUpdates()?.into_iter().filter_map(|update| {
        if update.IsDriver().unwrap_or(false) {
            return None;
        }
        Some(Update {
            title: update.Title().ok()?.to_string_lossy(),
            id: update.UpdateId().ok()?.to_string_lossy(),
            action: update.CurrentAction().map(|action| action.to_string_lossy()).unwrap_or_default(),
        })
    }).collect();
    Ok(Snapshot { updates, scanning: manager.IsScanning()?, working: manager.IsWorking()? })
}

fn with_manager<T>(run: impl FnOnce(WindowsUpdateManager) -> T) -> comum::windows::core::Result<T> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let result = WindowsUpdateManager::CreateInstance(&HSTRING::from("WacOS.SystemSettings")).map(run);
    unsafe { CoUninitialize() };
    result
}

pub(super) fn snapshot() -> Option<Snapshot> {
    with_manager(|manager| read(&manager)).ok()?.ok()
}

pub(super) enum ScanResult {
    Complete(Vec<Update>, bool),
    Unfinished,
    Unavailable,
    Failed,
}

fn scan(manager: WindowsUpdateManager) -> comum::windows::core::Result<ScanResult> {
    let (sender, events) = mpsc::channel();
    let handler = TypedEventHandler::new(move |_: &Option<WindowsUpdateManager>,
        args: &Option<WindowsUpdateScanCompletedEventArgs>| {
        if let Some(args) = args {
            let _ = sender.send(args.Succeeded().unwrap_or(false));
        }
        Ok(())
    });
    let token = manager.ScanCompleted(&handler)?;
    let result = (|| {
        if !manager.IsScanning()? {
            manager.StartScan(true)?;
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        let (mut successful, mut failed) = (false, false);
        while Instant::now() < deadline {
            match events.recv_timeout(Duration::from_millis(350)) {
                Ok(true) => successful = true,
                Ok(false) => failed = true,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(ScanResult::Failed),
                Err(mpsc::RecvTimeoutError::Timeout) if (successful || failed) && !manager.IsScanning()? => {
                    if !successful {
                        return Ok(ScanResult::Failed);
                    }
                    return Ok(ScanResult::Complete(read(&manager)?.updates, failed));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
        Ok(ScanResult::Unfinished)
    })();
    let _ = manager.RemoveScanCompleted(token);
    result
}

pub(super) fn scan_now() -> ScanResult {
    match with_manager(scan) {
        Ok(Ok(result)) => result,
        Err(error) if error.code() == HRESULT(0x80040154u32 as i32)
            || error.code() == HRESULT(0x80040111u32 as i32) => ScanResult::Unavailable,
        _ => ScanResult::Failed,
    }
}
