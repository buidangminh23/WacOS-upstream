use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;

use comum::windows::core::PWSTR;
use comum::windows::Win32::Foundation::{GlobalFree, HGLOBAL};
use comum::windows::Win32::Networking::WinHttp::{
    WinHttpCrackUrl, ICU_REJECT_USERPWD, URL_COMPONENTS,
};
use comum::windows::Win32::Networking::WinInet::*;
use comum::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK};
use comum::{app2d, tr};

use crate::modelo::{Page, Row};
use crate::paginas::{button, g0, note, toggle, value_s};
use crate::{ask_text, rebuild, w_comum};

const TITLE: &str = "Proxies";
const READ_FAILED: &str = "Não foi possível ler as configurações de proxy.";
const SAVE_FAILED: &str = "Não foi possível salvar as configurações de proxy.";
const POLICY_MANAGED: &str = "O proxy deste dispositivo é gerenciado pela organização.";
const CONFIRM_CHANGE: &str = "Com um proxy errado, os apps e o navegador ficam sem internet. Você pode voltar aqui e desligar.";

fn option_list(option: &mut INTERNET_PER_CONN_OPTIONW) -> INTERNET_PER_CONN_OPTION_LISTW {
    INTERNET_PER_CONN_OPTION_LISTW {
        dwSize: size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32,
        dwOptionCount: 1,
        pOptions: option,
        ..Default::default()
    }
}

fn query(option: &mut INTERNET_PER_CONN_OPTIONW) -> bool {
    let mut list = option_list(option);
    let mut size = list.dwSize;
    unsafe {
        InternetQueryOptionW(
            None,
            INTERNET_OPTION_PER_CONNECTION_OPTION,
            Some((&mut list as *mut INTERNET_PER_CONN_OPTION_LISTW).cast::<c_void>()),
            &mut size,
        )
        .is_ok()
    }
}

fn read_flags_for(id: INTERNET_PER_CONN) -> Option<u32> {
    let mut option = INTERNET_PER_CONN_OPTIONW {
        dwOption: id,
        ..Default::default()
    };
    query(&mut option).then(|| unsafe { option.Value.dwValue })
}

fn read_flags() -> Option<u32> {
    read_flags_for(INTERNET_PER_CONN(INTERNET_PER_CONN_FLAGS_UI))
        .or_else(|| read_flags_for(INTERNET_PER_CONN_FLAGS))
}

fn read_text(id: INTERNET_PER_CONN) -> Option<String> {
    let mut option = INTERNET_PER_CONN_OPTIONW {
        dwOption: id,
        ..Default::default()
    };
    let ok = query(&mut option);
    unsafe {
        let text = option.Value.pszValue;
        if text.is_null() {
            return ok.then(String::new);
        }
        let result = if ok { text.to_string().ok() } else { None };
        let _ = GlobalFree(HGLOBAL(text.0.cast()));
        result
    }
}

fn is_managed() -> bool {
    w_comum::dword_or(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings",
        "ProxySettingsPerUser",
        1,
    ) == 0
}

fn write(option: &mut INTERNET_PER_CONN_OPTIONW) -> bool {
    if is_managed() {
        return false;
    }
    let list = option_list(option);
    unsafe {
        if InternetSetOptionW(
            None,
            INTERNET_OPTION_PER_CONNECTION_OPTION,
            Some((&list as *const INTERNET_PER_CONN_OPTION_LISTW).cast::<c_void>()),
            list.dwSize,
        )
        .is_err()
        {
            return false;
        }
        let _ = InternetSetOptionW(None, INTERNET_OPTION_PROXY_SETTINGS_CHANGED, None, 0);
        let _ = InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0);
        true
    }
}

fn set_flag(mask: u32, on: bool, required: Option<TextField>) -> Result<(), &'static str> {
    let flags = read_flags().ok_or(READ_FAILED)?;
    if (flags & mask != 0) == on {
        return Ok(());
    }
    let required = required.filter(|_| on);
    check_required(required)?;
    if w_comum::confirma("Mudar o proxy?", CONFIRM_CHANGE) {
        check_required(required)?;
        let flags = read_flags().ok_or(READ_FAILED)?;
        let mut option = INTERNET_PER_CONN_OPTIONW {
            dwOption: INTERNET_PER_CONN_FLAGS,
            Value: INTERNET_PER_CONN_OPTIONW_0 {
                dwValue: updated_flags(flags, mask, on),
            },
        };
        if !write(&mut option) || read_flags().is_none_or(|current| (current & mask != 0) != on) {
            return Err(SAVE_FAILED);
        }
    }
    Ok(())
}

fn check_required(required: Option<TextField>) -> Result<(), &'static str> {
    if let Some(field) = required {
        if read_text(field.id).ok_or(READ_FAILED)?.trim().is_empty() {
            return Err(field.prompt);
        }
    }
    Ok(())
}

fn updated_flags(flags: u32, mask: u32, on: bool) -> u32 {
    let updated = if on { flags | mask } else { flags & !mask };
    if updated == 0 {
        PROXY_TYPE_DIRECT
    } else {
        updated
    }
}

#[derive(Clone, Copy)]
struct TextField {
    id: INTERNET_PER_CONN,
    label: &'static str,
    prompt: &'static str,
    required_flag: u32,
}

const PAC: TextField = TextField {
    id: INTERNET_PER_CONN_AUTOCONFIG_URL,
    label: "Endereço do script",
    prompt: "Digite o endereço HTTP ou HTTPS do script.",
    required_flag: PROXY_TYPE_AUTO_PROXY_URL,
};
const SERVER: TextField = TextField {
    id: INTERNET_PER_CONN_PROXY_SERVER,
    label: "Servidor do proxy",
    prompt: "Endereço e porta, por exemplo 192.168.0.10:8080",
    required_flag: PROXY_TYPE_PROXY,
};
const BYPASS: TextField = TextField {
    id: INTERNET_PER_CONN_PROXY_BYPASS,
    label: "Não usar o proxy para",
    prompt: "Separe os endereços por ponto e vírgula.",
    required_flag: 0,
};

fn valid_pac_url(url: &str) -> bool {
    if url.is_empty()
        || url.contains(|character: char| character.is_whitespace() || character.is_control())
    {
        return false;
    }
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        ..Default::default()
    };
    let parsed = unsafe { WinHttpCrackUrl(&wide, ICU_REJECT_USERPWD.0, &mut parts).is_ok() };
    parsed && parts.dwHostNameLength > 0
}

fn save_text(field: TextField, value: &str) -> Result<(), &'static str> {
    let current = read_text(field.id).ok_or(READ_FAILED)?;
    if current == value {
        return Ok(());
    }
    let can_clear = || {
        if value.is_empty()
            && field.required_flag != 0
            && read_flags().ok_or(READ_FAILED)? & field.required_flag != 0
        {
            Err("Desative esta opção antes de apagar o endereço.")
        } else {
            Ok(())
        }
    };
    can_clear()?;
    if value.contains(char::is_control)
        || (field.id == PAC.id && !value.is_empty() && !valid_pac_url(value))
    {
        return Err(field.prompt);
    }
    if w_comum::confirma("Mudar o proxy?", CONFIRM_CHANGE) {
        can_clear()?;
        let mut wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let mut option = INTERNET_PER_CONN_OPTIONW {
            dwOption: field.id,
            Value: INTERNET_PER_CONN_OPTIONW_0 {
                pszValue: PWSTR(wide.as_mut_ptr()),
            },
        };
        if !write(&mut option) || read_text(field.id).as_deref() != Some(value) {
            return Err(SAVE_FAILED);
        }
    }
    Ok(())
}

fn finish(result: Result<(), &'static str>) {
    if let Err(message) = result {
        app2d::message_box(&tr(message), &tr(TITLE), MB_OK | MB_ICONWARNING);
    }
    rebuild();
}

fn text_row(field: TextField, editable: bool) -> Row {
    let Some(value) = read_text(field.id) else {
        return value_s(field.label, "Indisponível");
    };
    if !editable {
        let mut row = value_s(field.label, &value);
        row.literal_value = true;
        return row;
    }
    button(
        field.label,
        "Editar…",
        move || {
            let Some(current) = read_text(field.id) else {
                finish(Err(READ_FAILED));
                return;
            };
            ask_text(
                &tr(field.label),
                &tr(field.prompt),
                "OK",
                false,
                Rc::new(move |text| finish(save_text(field, text.trim()))),
                &current,
            );
        },
        &value,
    )
}

fn mode_row(label: &str, flags: u32, mask: u32, field: Option<TextField>, editable: bool) -> Row {
    let on = flags & mask != 0;
    if editable {
        toggle(
            label,
            move || on,
            move |value| finish(set_flag(mask, value, field)),
            "",
        )
    } else {
        value_s(label, if on { "Ligado" } else { "Desligado" })
    }
}

pub(super) fn manual_enabled() -> bool {
    read_flags().is_some_and(|flags| flags & PROXY_TYPE_PROXY != 0)
}

pub(super) fn page() -> Page {
    let mut page = Page::default();
    let Some(flags) = read_flags() else {
        page.groups.push(g0(vec![note(READ_FAILED)]));
        return page;
    };
    let editable = !is_managed();
    if !editable {
        page.groups.push(g0(vec![note(POLICY_MANAGED)]));
    }
    page.groups.push(g0(vec![
        mode_row(
            "Detectar configurações automaticamente",
            flags,
            PROXY_TYPE_AUTO_DETECT,
            None,
            editable,
        ),
        mode_row(
            "Configuração automática (PAC)",
            flags,
            PROXY_TYPE_AUTO_PROXY_URL,
            Some(PAC),
            editable,
        ),
        text_row(PAC, editable),
    ]));
    page.groups.push(g0(vec![
        mode_row(
            "Proxy da web (HTTP e HTTPS)",
            flags,
            PROXY_TYPE_PROXY,
            Some(SERVER),
            editable,
        ),
        text_row(SERVER, editable),
        text_row(BYPASS, editable),
    ]));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_flags_preserve_unrelated_modes() {
        let original = PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY | PROXY_TYPE_AUTO_PROXY_URL;
        assert_eq!(
            updated_flags(original, PROXY_TYPE_AUTO_DETECT, true),
            original | PROXY_TYPE_AUTO_DETECT
        );
        assert_eq!(
            updated_flags(original, PROXY_TYPE_AUTO_PROXY_URL, false),
            PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY
        );
        assert_eq!(
            updated_flags(PROXY_TYPE_AUTO_DETECT, PROXY_TYPE_AUTO_DETECT, false),
            PROXY_TYPE_DIRECT
        );
    }

    #[test]
    fn validates_pac_url_without_network_access() {
        assert!(!valid_pac_url(""));
        assert!(valid_pac_url("https://proxy.example/config.pac"));
        assert!(valid_pac_url("http://[::1]:8080/config.pac?name=test"));
        assert!(!valid_pac_url("https:///config.pac"));
        assert!(!valid_pac_url("http://user:pwd@proxy.example/config.pac"));
        assert!(!valid_pac_url("file:///config.pac"));
        assert!(!valid_pac_url("https://proxy.example/config file.pac"));
    }
}
