use std::io;
use std::path::{Path, PathBuf};

use crate::windows::core::PWSTR;
use crate::windows::Win32::System::Com::CoTaskMemFree;
use crate::windows::Win32::UI::Shell::{IAssocHandler, SHAssocEnumHandlers, ASSOC_FILTER_NONE};
use crate::{ajustes, pc, wz};

type Entries = Vec<(String, String)>;

fn path() -> io::Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA")
        .filter(|path| !path.is_empty())
        .ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(appdata).join("Shell").join("abrir-com.txt"))
}

fn parse(contents: &str) -> Entries {
    contents
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(extension, id)| (extension.trim().to_lowercase(), id.trim().to_owned()))
        .filter(|(extension, id)| !extension.is_empty() && !id.is_empty())
        .collect()
}

fn read(path: &Path) -> io::Result<Entries> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(parse(&contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn selection(extension: &str) -> io::Result<Option<String>> {
    let canonical = extension.trim().to_lowercase();
    Ok(read(&path()?)?
        .into_iter()
        .find(|(key, _)| *key == canonical)
        .map(|(_, id)| id))
}

fn update(path: &Path, extension: &str, handler: Option<&str>) -> io::Result<()> {
    let canonical = extension.trim().to_lowercase();
    if !canonical.starts_with('.')
        || canonical.len() < 2
        || canonical.contains(char::is_control)
        || handler.is_some_and(|id| id.trim().is_empty() || id.contains(char::is_control))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    ajustes::com_trava(|| {
        let mut entries = read(path)?;
        let before = entries.len();
        entries.retain(|(key, _)| *key != canonical);
        if let Some(id) = handler {
            entries.push((canonical, id.to_owned()));
        } else if entries.len() == before {
            return Ok(());
        }
        let mut contents = String::from("\u{feff}");
        for (key, id) in entries {
            contents.push_str(&format!("{key}\t{id}\n"));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        ajustes::gravar_texto_atomico_sem_trava(path, contents.as_bytes())
    })?
}

pub fn set_selection(extension: &str, handler: Option<&str>) -> io::Result<()> {
    update(&path()?, extension, handler)
}

fn task_string(raw: PWSTR) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    let text = unsafe {
        let value = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        value
    };
    text.filter(|value| !value.trim().is_empty())
}

pub fn handler_id(handler: &IAssocHandler) -> Option<String> {
    let id = unsafe { handler.GetName().ok().and_then(task_string) }?;
    let executable = Path::new(&id);
    if executable.is_absolute() && !id.starts_with(r"\\") && !executable.is_file() {
        return None;
    }
    Some(id)
}

pub fn handler_label(handler: &IAssocHandler) -> Option<String> {
    unsafe { handler.GetUIName().ok().and_then(task_string) }
}

pub fn handlers(extension: &str) -> crate::windows::core::Result<Vec<IAssocHandler>> {
    let extension = wz(extension);
    let mut list = Vec::new();
    unsafe {
        let enumerator = SHAssocEnumHandlers(pc(&extension), ASSOC_FILTER_NONE)?;
        loop {
            let mut handler = [None];
            let mut count = 0;
            enumerator.Next(&mut handler, Some(&mut count))?;
            match handler[0].take() {
                Some(handler) if count == 1 => list.push(handler),
                _ => break,
            }
        }
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_and_resets_one_extension_without_rewriting_others() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wacos-file-associations-{}-{nonce}.txt",
            std::process::id(),
        ));
        std::fs::write(&path, "\u{feff}.pdf\tReader!App\r\n.mp4\tVideo!App\r\n").unwrap();
        update(&path, ".PDF", Some("Alternate!App")).unwrap();
        assert_eq!(
            read(&path).unwrap(),
            vec![
                (".mp4".into(), "Video!App".into()),
                (".pdf".into(), "Alternate!App".into()),
            ]
        );
        update(&path, ".pdf", None).unwrap();
        assert_eq!(
            read(&path).unwrap(),
            vec![(".mp4".into(), "Video!App".into())]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_existing_bom_crlf_and_retains_stable_handler_ids() {
        let entries =
            parse("\u{feff}.PDF\tC:\\Apps\\Reader.exe\r\n.mp4\tPackage_123!App\r\ninvalid\r\n");
        assert_eq!(
            entries,
            vec![
                (".pdf".into(), "C:\\Apps\\Reader.exe".into()),
                (".mp4".into(), "Package_123!App".into()),
            ]
        );
    }
}
