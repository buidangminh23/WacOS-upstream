use std::rc::Rc;

use comum::windows::core::{HRESULT, PCWSTR, PWSTR};
use comum::windows::Win32::Foundation::ERROR_NO_ASSOCIATION;
use comum::windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use comum::windows::Win32::UI::Shell::{
    ApplicationAssociationRegistration, AssocQueryStringW, IApplicationAssociationRegistration,
    AL_EFFECTIVE, ASSOCF, ASSOCF_IS_PROTOCOL, ASSOCF_NOFIXUPS, ASSOCSTR_FRIENDLYAPPNAME,
    AT_FILEEXTENSION, AT_URLPROTOCOL,
};
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};
use comum::{app2d, from_w, pc, tr, wz};

use crate::modelo::{Page, Row};
use crate::paginas::{button, g, g0, note, value_s};
use crate::{ask_text, push, w_comum};

const TITLE: &str = "Aplicativos Padrão";
const PROMPT: &str = "Digite uma extensão ou um protocolo, como .pdf ou https.";
const PROTOCOLS: &[&str] = &["https", "http", "mailto"];
const FILES: &[&str] = &[
    ".pdf", ".html", ".txt", ".png", ".jpg", ".webp", ".mp3", ".mp4", ".zip", ".docx", ".xlsx",
];

fn normalize(query: &str) -> Option<String> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    if let Some(extension) = query.strip_prefix('.') {
        if extension.is_empty()
            || extension.chars().any(|c| {
                c.is_control()
                    || c.is_whitespace()
                    || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
        {
            return None;
        }
        return Some(query.to_ascii_lowercase());
    }
    let mut chars = query.chars();
    if !chars.next()?.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    Some(query.to_ascii_lowercase())
}

fn registration() -> Option<IApplicationAssociationRegistration> {
    unsafe {
        CoCreateInstance(
            &ApplicationAssociationRegistration,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .ok()
    }
}

fn friendly_name(association: &str, flags: ASSOCF) -> Option<String> {
    let identifier = wz(association);
    let mut len = 0;
    unsafe {
        let _ = AssocQueryStringW(
            flags,
            ASSOCSTR_FRIENDLYAPPNAME,
            pc(&identifier),
            PCWSTR::null(),
            PWSTR::null(),
            &mut len,
        );
        if len == 0 || len > 4096 {
            return None;
        }
        let mut buffer = vec![0u16; len as usize];
        AssocQueryStringW(
            flags,
            ASSOCSTR_FRIENDLYAPPNAME,
            pc(&identifier),
            PCWSTR::null(),
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()
        .ok()?;
        let name = from_w(&buffer);
        (!name.trim().is_empty()).then_some(name)
    }
}

fn current_default(
    registration: &IApplicationAssociationRegistration,
    key: &str,
) -> Result<Option<String>, ()> {
    let (kind, flags) = if key.starts_with('.') {
        (AT_FILEEXTENSION, ASSOCF_NOFIXUPS)
    } else {
        (AT_URLPROTOCOL, ASSOCF_NOFIXUPS | ASSOCF_IS_PROTOCOL)
    };
    let query = wz(key);
    let prog_id = unsafe {
        let id = match registration.QueryCurrentDefault(pc(&query), kind, AL_EFFECTIVE) {
            Ok(id) => id,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_ASSOCIATION.0) => {
                return Ok(None)
            }
            Err(_) => return Err(()),
        };
        if id.is_null() {
            return Err(());
        }
        let converted = id.to_string().map_err(|_| ());
        CoTaskMemFree(Some(id.0.cast()));
        converted?
    };
    let is_identifier = !prog_id.is_empty()
        && !prog_id
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '\\' | '/' | '"' | ':'));
    let name = if is_identifier {
        friendly_name(&prog_id, ASSOCF_NOFIXUPS)
    } else {
        None
    };
    let name = name
        .or_else(|| friendly_name(key, flags))
        .or_else(|| is_identifier.then_some(prog_id));
    name.map(Some).ok_or(())
}

fn association_row(registration: &IApplicationAssociationRegistration, key: &str) -> Row {
    match current_default(registration, key) {
        Ok(Some(name)) => {
            let mut row = value_s(key, &name);
            row.literal_value = true;
            row
        }
        Ok(None) => value_s(key, "Sem aplicativo padrão"),
        Err(()) => value_s(key, "Indisponível"),
    }
}

fn change_link() -> Row {
    w_comum::so_windows(
        "Alterar aplicativos padrão",
        "ms-settings:defaultapps",
        "O Windows exige confirmação na interface do sistema.",
    )
}

fn lookup() {
    ask_text(
        &tr("Consultar associação"),
        &tr(PROMPT),
        &tr("Consultar"),
        false,
        Rc::new(|query| {
            let Some(key) = normalize(&query) else {
                app2d::message_box(&tr(PROMPT), &tr(TITLE), MB_OK | MB_ICONWARNING);
                return;
            };
            push(
                "Consultar associação",
                Rc::new(move || {
                    let mut page = Page::default();
                    if let Some(registration) = registration() {
                        page.groups
                            .push(g0(vec![association_row(&registration, &key)]));
                    } else {
                        page.groups.push(g0(vec![note(
                            "Não foi possível consultar os aplicativos padrão.",
                        )]));
                    }
                    page.groups.push(g0(vec![change_link()]));
                    page
                }),
            );
        }),
        "",
    );
}

pub fn default_apps() -> Page {
    let mut page = Page::default();
    if let Some(registration) = registration() {
        page.groups.push(g(
            PROTOCOLS
                .iter()
                .map(|key| association_row(&registration, key))
                .collect(),
            "Protocolos",
            "",
        ));
        page.groups.push(g(
            FILES
                .iter()
                .map(|key| association_row(&registration, key))
                .collect(),
            "Tipos de arquivo",
            "",
        ));
        page.groups.push(g0(vec![button(
            "Consultar associação",
            "Consultar",
            lookup,
            "",
        )]));
    } else {
        page.groups.push(g0(vec![note(
            "Não foi possível consultar os aplicativos padrão.",
        )]));
    }
    page.groups.push(g0(vec![change_link()]));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_extensions_and_protocols_without_accepting_paths_or_urls() {
        assert_eq!(normalize(" .PDF ").as_deref(), Some(".pdf"));
        assert_eq!(normalize(".C++").as_deref(), Some(".c++"));
        assert_eq!(normalize("WEB+custom").as_deref(), Some("web+custom"));
        assert!(normalize(".").is_none());
        assert!(normalize("C:\\test.pdf").is_none());
        assert!(normalize("https://example.com").is_none());
        assert!(normalize(".pdf\0").is_none());
    }
}
