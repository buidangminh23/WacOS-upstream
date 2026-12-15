use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;
use windows::core::{factory, Interface, Result, HSTRING};
use windows::ApplicationModel::DataTransfer::{DataPackage, DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::{Collections::IIterable, EventRegistrationToken, TypedEventHandler};
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::System::Threading::{ThreadPool, WorkItemHandler};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IDataTransferManagerInterop;

thread_local! {
    static SOURCE: Cell<Option<(DataTransferManager, EventRegistrationToken)>> = const { Cell::new(None) };
}

fn populate(data: &DataPackage, paths: &[String], title: &HSTRING) -> Result<()> {
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        let name = HSTRING::from(path);
        let item: IStorageItem = if Path::new(path).is_dir() {
            StorageFolder::GetFolderFromPathAsync(&name)?.get()?.cast()?
        } else {
            StorageFile::GetFileFromPathAsync(&name)?.get()?.cast()?
        };
        items.push(Some(item));
    }
    let items: IIterable<IStorageItem> = items.try_into()?;
    data.Properties()?.SetTitle(title)?;
    data.SetStorageItemsReadOnly(&items)
}

pub fn show(owner: HWND, paths: Vec<String>) -> Result<()> {
    let title = match paths.as_slice() {
        [] => return Ok(()),
        [path] => path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path).to_owned(),
        _ => crate::cf!(crate::tr("%d itens"), paths.len() as i32),
    };
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager = unsafe { interop.GetForWindow::<_, DataTransferManager>(owner)? };
    if let Some((previous, token)) = SOURCE.take() {
        previous.RemoveDataRequested(token)?;
    }
    let paths = Arc::new(paths);
    let failure = HSTRING::from(crate::tr("Não foi possível concluir a ação"));
    let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let request = args.Request()?;
        let deferral = request.GetDeferral()?;
        let paths = paths.clone();
        let title = HSTRING::from(&title);
        let message = failure.clone();
        let work = {
            let request = request.clone();
            let deferral = deferral.clone();
            WorkItemHandler::new(move |_| {
                if request.Data().and_then(|data| populate(&data, &paths, &title)).is_err() {
                    let _ = request.FailWithDisplayText(&message);
                }
                deferral.Complete()
            })
        };
        if ThreadPool::RunAsync(&work).is_err() {
            let _ = request.FailWithDisplayText(&failure);
            deferral.Complete()?;
        }
        Ok(())
    });
    let token = manager.DataRequested(&handler)?;
    if let Err(error) = unsafe { interop.ShowShareUIForWindow(owner) } {
        let _ = manager.RemoveDataRequested(token);
        return Err(error);
    }
    SOURCE.set(Some((manager, token)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

    #[test]
    fn shares_all_items_or_none() -> Result<()> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let result = check_package();
        unsafe { RoUninitialize() };
        result
    }

    fn check_package() -> Result<()> {
        let file = std::env::current_exe().unwrap();
        let folder = std::env::current_dir().unwrap();
        let mut paths = vec![file.display().to_string(), folder.display().to_string()];
        let title = HSTRING::from("Share test");
        let data = DataPackage::new()?;
        populate(&data, &paths, &title)?;
        let view = data.GetView()?;
        assert_eq!(view.Properties()?.Title()?, title);
        let items = view.GetStorageItemsAsync()?.get()?;
        assert_eq!(items.Size()?, 2);
        for (index, path) in paths.iter().enumerate() {
            assert_eq!(items.GetAt(index as u32)?.Path()?.to_string_lossy(), *path);
        }
        paths.push(file.join("missing.png").display().to_string());
        let invalid = DataPackage::new()?;
        assert!(populate(&invalid, &paths, &title).is_err());
        assert_eq!(invalid.GetView()?.AvailableFormats()?.Size()?, 0);
        Ok(())
    }
}
