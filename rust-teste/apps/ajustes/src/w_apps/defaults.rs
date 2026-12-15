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
use comum::{app2d, file_associations, from_w, pc, tr, wz};

use crate::modelo::{Page, Row};
use crate::paginas::{button, g, g0, link_v, note, value_s};
use crate::{ask_text, push, w_comum};

const TITLE: &str = "Aplicativos Padrão";
const FINDER: &str = "Escolher para o Finder…";
const WINDOWS_DEFAULT: &str = "Padrão do Windows";
const SAVE_FAILED: &str = "Não foi possível salvar a escolha do Finder.";
const UNAVAILABLE: &str = "O aplicativo escolhido não está mais disponível.";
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

fn association_value(
    registration: Option<&IApplicationAssociationRegistration>,
    key: &str,
) -> String {
    match registration.map(|registrar| current_default(registrar, key)) {
        Some(Ok(Some(name))) => name,
        Some(Ok(None)) => tr("Sem aplicativo padrão"),
        _ => tr("Indisponível"),
    }
}

fn protocol_row(registration: Option<&IApplicationAssociationRegistration>, key: &str) -> Row {
    w_comum::so_windows(
        key,
        "ms-settings:defaultapps",
        &association_value(registration, key),
    )
}

fn file_row(registration: Option<&IApplicationAssociationRegistration>, key: &'static str) -> Row {
    let name = association_value(registration, key);
    let mut row = link_v(
        key,
        move || push(key, Rc::new(move || file_detail(key))),
        0,
        0,
        move || name.clone(),
    );
    row.literal_value = true;
    row.detail = FINDER.to_string();
    row
}

struct Candidate {
    id: String,
    label: String,
}

fn candidates(key: &str) -> comum::windows::core::Result<Vec<Candidate>> {
    let mut candidates: Vec<Candidate> = Vec::new();
    for handler in file_associations::handlers(key)? {
        let Some(id) = file_associations::handler_id(&handler) else {
            continue;
        };
        if let Some(label) = file_associations::handler_label(&handler) {
            if !candidates
                .iter()
                .any(|candidate| candidate.id.eq_ignore_ascii_case(&id))
            {
                candidates.push(Candidate { id, label });
            }
        }
    }
    candidates.sort_by_cached_key(|item| item.label.to_lowercase());
    Ok(candidates)
}

fn save_choice(key: &str, id: Option<&str>) {
    if crate::modo_foto() {
        return;
    }
    let result = if id.is_some_and(|id| {
        candidates(key).map_or(true, |apps| {
            !apps.iter().any(|app| app.id.eq_ignore_ascii_case(id))
        })
    }) {
        Err(UNAVAILABLE)
    } else {
        file_associations::set_selection(key, id).map_err(|_| SAVE_FAILED)
    };
    if let Err(message) = result {
        app2d::message_box(&tr(message), &tr(TITLE), MB_OK | MB_ICONWARNING);
    }
    crate::rebuild();
}

fn setting_value(label: &str, value: &str) -> Row {
    let mut row = value_s(label, value);
    row.literal_value = true;
    row
}

fn file_detail(key: &str) -> Page {
    let mut page = Page::default();
    let windows_default = association_value(registration().as_ref(), key);
    page.groups.push(g0(vec![
        setting_value(WINDOWS_DEFAULT, &windows_default),
        change_link(),
    ]));
    let selected = match file_associations::selection(key) {
        Ok(selected) => selected,
        Err(_) => {
            page.groups
                .push(g0(vec![note("Não foi possível ler a escolha do Finder.")]));
            return page;
        }
    };
    let mut state = Vec::new();
    if selected.is_some() {
        let key = key.to_owned();
        state.push(button(
            "Remover escolha do Finder",
            "Restaurar",
            move || save_choice(&key, None),
            "",
        ));
    }
    let apps = match candidates(key) {
        Ok(apps) => apps,
        Err(_) => {
            state.push(note(
                "Não foi possível consultar os aplicativos compatíveis.",
            ));
            page.groups.push(g0(state));
            return page;
        }
    };
    let selected_label = selected
        .as_deref()
        .and_then(|id| apps.iter().find(|app| app.id.eq_ignore_ascii_case(id)));
    let effective = match (&selected, selected_label) {
        (None, _) => tr("Padrão do Finder"),
        (_, Some(app)) => app.label.clone(),
        _ => tr(UNAVAILABLE),
    };
    state.insert(0, setting_value("Abrir no Finder", &effective));
    page.groups.push(g0(state));
    if apps.is_empty() {
        page.groups
            .push(g0(vec![note("Nenhum aplicativo compatível encontrado.")]));
        return page;
    }
    let rows = apps
        .iter()
        .map(|app| {
            let repeated_label = apps
                .iter()
                .filter(|other| other.label.eq_ignore_ascii_case(&app.label))
                .count()
                > 1;
            let detail = if repeated_label { app.id.as_str() } else { "" };
            let key = key.to_owned();
            let id = app.id.clone();
            button(
                &app.label,
                "Selecionar",
                move || save_choice(&key, Some(&id)),
                detail,
            )
        })
        .collect();
    page.groups.push(g(
        rows,
        "Aplicativos compatíveis",
        "Esta escolha vale ao abrir arquivos com esta extensão no Finder.",
    ));
    page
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
                    if key.starts_with('.') {
                        return file_detail(&key);
                    }
                    let mut page = Page::default();
                    page.groups
                        .push(g0(vec![protocol_row(registration().as_ref(), &key)]));
                    page
                }),
            );
        }),
        "",
    );
}

pub fn default_apps() -> Page {
    let mut page = Page::default();
    page.groups.push(g0(vec![change_link()]));
    let registration = registration();
    page.groups.push(g(
        PROTOCOLS
            .iter()
            .map(|key| protocol_row(registration.as_ref(), key))
            .collect(),
        "Protocolos",
        "",
    ));
    page.groups.push(g(
        FILES
            .iter()
            .map(|key| file_row(registration.as_ref(), key))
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
