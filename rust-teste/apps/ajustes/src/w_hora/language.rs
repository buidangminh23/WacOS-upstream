use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;
use super::*;

const KEYBOARD_LAYOUTS: &str = "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts";
const LOAD_LANGUAGES: &str = r#"
$items = @(Get-WinUserLanguageList | ForEach-Object {
    $name = [string]$_.LocalizedName
    if (-not $name) { $name = [string]$_.LanguageTag }
    @{tag=[string]$_.LanguageTag; name=$name; inputs=@($_.InputMethodTips | ForEach-Object { [string]$_ })}
})
$display = Get-WinUILanguageOverride
$input = Get-WinDefaultInputMethodOverride
ConvertTo-Json -InputObject @{languages=$items; display=[string]$display.Name; input=[string]$input.InputMethodTip} -Depth 5 -Compress
"#;

#[derive(Clone, Deserialize)]
struct Language {
    tag: String,
    name: String,
    inputs: Vec<String>,
}

#[derive(Clone, Deserialize)]
struct LanguagePreferences {
    languages: Vec<Language>,
    display: String,
    input: String,
}

#[derive(Clone)]
enum LanguageState {
    Idle,
    Loading,
    Ready(LanguagePreferences),
    Unavailable,
}

static LANGUAGE_STATE: Mutex<LanguageState> = Mutex::new(LanguageState::Idle);
static LOCALE_NAMES: OnceLock<Vec<(String, String)>> = OnceLock::new();
static KEYBOARD_NAMES: OnceLock<Vec<(String, String)>> = OnceLock::new();

fn load() -> LanguageState {
    wc::ps_saida(&format!("$ErrorActionPreference='Stop';{LOAD_LANGUAGES}"), 12_000)
        .and_then(|output| serde_json::from_str::<LanguagePreferences>(output.trim()).ok())
        .filter(|preferences| !preferences.languages.is_empty())
        .map_or(LanguageState::Unavailable, LanguageState::Ready)
}

fn language_state() -> LanguageState {
    let mut state = LANGUAGE_STATE.lock().unwrap();
    if matches!(*state, LanguageState::Idle) {
        *state = LanguageState::Loading;
        std::thread::spawn(|| {
            *LANGUAGE_STATE.lock().unwrap() = load();
            crate::na_interface(Box::new(rebuild));
        });
    }
    state.clone()
}

fn error_row(state: LanguageState) -> Row {
    match state {
        LanguageState::Unavailable => button(
            "Não foi possível ler os idiomas do Windows.", "Tentar novamente", || {
                *LANGUAGE_STATE.lock().unwrap() = LanguageState::Idle;
                rebuild();
            }, "",
        ),
        _ => note("Carregando idiomas…"),
    }
}

fn powershell_string(value: &str) -> String {
    let bytes = value.as_bytes().iter().map(u8::to_string).collect::<Vec<_>>().join(",");
    format!("([Text.Encoding]::UTF8.GetString([byte[]]@({bytes})))")
}

fn change(script: String, requires_sign_in: bool) {
    if crate::modo_foto() {
        return;
    }
    let mut state = LANGUAGE_STATE.lock().unwrap();
    if matches!(*state, LanguageState::Loading) {
        return;
    }
    *state = LanguageState::Loading;
    drop(state);
    std::thread::spawn(move || {
        let script = format!("$ErrorActionPreference='Stop'; {script}; Write-Output 'WACOS_OK'");
        let ok = wc::ps_saida(&script, 20_000)
            .is_some_and(|output| output.lines().any(|line| line.trim() == "WACOS_OK"));
        *LANGUAGE_STATE.lock().unwrap() = load();
        crate::na_interface(Box::new(move || {
            rebuild();
            if !ok {
                app2d::message_box(&tr("Não foi possível salvar este ajuste de idioma ou teclado."),
                    &tr("Idioma do Windows"), MB_OK | MB_ICONERROR);
            } else if requires_sign_in {
                app2d::message_box(&tr("Saia da sessão e entre novamente para usar o novo idioma de exibição."),
                    &tr("Idioma de exibição do Windows"), MB_OK | MB_ICONINFORMATION);
            }
        }));
    });
    rebuild();
}

fn edit_language_list(script: String) {
    change(format!(r#"
$items = Get-WinUserLanguageList
{script}
if ($items.Count -lt 1) {{ throw 'Empty language list' }}
Set-WinUserLanguageList -LanguageList $items -Force
"#), false);
}

unsafe extern "system" fn collect_locale(locale: PCWSTR, _: u32, target: LPARAM) -> BOOL {
    if let Ok(tag) = locale.to_string() {
        (*(target.0 as *mut Vec<String>)).push(tag);
    }
    TRUE
}

unsafe extern "system" fn collect_ui_language(locale: PCWSTR, target: isize) -> BOOL {
    if let Ok(tag) = locale.to_string() {
        (*(target as *mut Vec<String>)).push(tag);
    }
    TRUE
}

fn locale_names() -> &'static [(String, String)] {
    LOCALE_NAMES.get_or_init(|| {
        let mut tags = Vec::<String>::new();
        unsafe {
            let _ = EnumSystemLocalesEx(Some(collect_locale), LOCALE_SPECIFICDATA,
                LPARAM(&mut tags as *mut _ as isize), None);
        }
        tags.sort_unstable();
        tags.dedup();
        let mut names: Vec<_> = tags.into_iter().map(|tag| {
            let name = nome_local(&tag);
            (tag, name)
        }).collect();
        names.sort_by_key(|(_, name)| name.to_lowercase());
        names
    })
}

fn installed_display_languages() -> Vec<String> {
    let mut tags = Vec::<String>::new();
    unsafe {
        let _ = EnumUILanguagesW(Some(collect_ui_language), MUI_LANGUAGE_NAME, &mut tags as *mut _ as isize);
    }
    tags.sort_by_key(|tag| nome_local(tag).to_lowercase());
    tags
}

fn active_display_tag() -> String {
    let mut tag = [0u16; 85];
    unsafe {
        LCIDToLocaleName(GetUserDefaultUILanguage().into(), Some(&mut tag), 0);
    }
    from_w(&tag)
}

fn layouts() -> &'static [(String, String)] {
    KEYBOARD_NAMES.get_or_init(|| {
        let mut names: Vec<_> = wc::subkeys(HKEY_LOCAL_MACHINE, KEYBOARD_LAYOUTS).into_iter()
            .filter(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .filter_map(|id| {
                let path = format!("{KEYBOARD_LAYOUTS}\\{id}");
                mui(HKEY_LOCAL_MACHINE, &path, "Layout Display Name")
                    .or_else(|| wc::sz(HKEY_LOCAL_MACHINE, &path, "Layout Text"))
                    .filter(|name| !name.is_empty())
                    .map(|name| (id, name))
            }).collect();
        names.sort_by_key(|(_, name)| name.to_lowercase());
        names
    })
}

fn input_name(input: &str) -> String {
    let layout = input.split_once(':').map_or(input, |(_, layout)| layout);
    if layout.len() == 8 && layout.bytes().all(|b| b.is_ascii_hexdigit()) {
        let path = format!("{KEYBOARD_LAYOUTS}\\{layout}");
        if let Some(name) = mui(HKEY_LOCAL_MACHINE, &path, "Layout Display Name")
            .or_else(|| wc::sz(HKEY_LOCAL_MACHINE, &path, "Layout Text"))
            .filter(|name| !name.is_empty())
        {
            return name;
        }
    }
    input.to_string()
}

fn choose(title: &'static str, choices: Vec<(String, String)>, action: impl Fn(String) + 'static) {
    let action = Rc::new(action);
    crate::ask_text(title, "Pesquisar por nome ou código", "Buscar", false, Rc::new(move |search| {
        let terms: Vec<_> = search.split_whitespace().map(str::to_lowercase).collect();
        let matches: Vec<_> = choices.iter().filter(|(id, name)| {
            let search_text = format!("{name} {id}").to_lowercase();
            terms.iter().all(|term| search_text.contains(term))
        }).cloned().collect();
        let action = action.clone();
        crate::push(title, Rc::new(move || {
            let mut rows: Vec<_> = matches.iter().map(|(id, name)| {
                let id = id.clone();
                let action = action.clone();
                button(&format!("{name} ({id})"), "Selecionar", move || {
                    crate::go_back();
                    action(id.clone());
                }, "")
            }).collect();
            if rows.is_empty() {
                rows.push(note("Nenhum resultado"));
            }
            Page { groups: vec![g0(rows)], ..Default::default() }
        }));
    }), "");
}

pub(super) fn preferred_languages() -> Page {
    let state = language_state();
    let LanguageState::Ready(preferences) = state else {
        return Page { groups: vec![g0(vec![error_row(state)])], ..Default::default() };
    };
    let mut rows: Vec<_> = preferences.languages.iter().map(|language| {
        let tag = language.tag.clone();
        let name = language.name.clone();
        link(&language.name, move || {
            let tag = tag.clone();
            crate::push(&name, Rc::new(move || language_details(&tag)));
        }, 0xE774, C_BLUE)
    }).collect();
    rows.push(button("Adicionar um idioma", "Adicionar", move || {
        let choices = locale_names().iter().filter(|(tag, _)| !preferences.languages.iter().any(|item| {
            item.tag.eq_ignore_ascii_case(tag)
        })).cloned().collect();
        choose("Adicionar um idioma", choices, |tag| {
            let tag = powershell_string(&tag);
            edit_language_list(format!(
                "if ($items.LanguageTag -notcontains {tag}) {{ $items.Add({tag}) }}"
            ));
        });
    }, ""));
    Page { groups: vec![g0(rows)], ..Default::default() }
}

fn language_details(tag: &str) -> Page {
    let state = language_state();
    let LanguageState::Ready(preferences) = state else {
        return Page { groups: vec![g0(vec![error_row(state)])], ..Default::default() };
    };
    let Some(index) = preferences.languages.iter().position(|item| item.tag.eq_ignore_ascii_case(tag)) else {
        return Page { groups: vec![g0(vec![note("Indisponível")])], ..Default::default() };
    };
    let selected = preferences.languages[index].clone();
    let tag = selected.tag.clone();
    let mut keyboard_rows: Vec<_> = selected.inputs.iter().map(|input| {
        let name = input_name(input);
        if selected.inputs.len() <= 1 || input.eq_ignore_ascii_case(&preferences.input) {
            return value_s(&name, "");
        }
        let (tag, input) = (powershell_string(&tag), powershell_string(input));
        button(&name, "Remover", move || {
            edit_language_list(format!(r#"
$item = $items | Where-Object {{ $_.LanguageTag -eq {tag} }} | Select-Object -First 1
if ($null -eq $item -or $item.InputMethodTips.Count -le 1 -or
    (Get-WinDefaultInputMethodOverride).InputMethodTip -eq {input}) {{ throw 'Input is required' }}
[void]$item.InputMethodTips.Remove({input})
"#));
        }, "")
    }).collect();
    let locale = wz(&tag);
    let lcid = unsafe { LocaleNameToLCID(pc(&locale), 0) };
    if !matches!(lcid, 0 | 0x0C00 | 0x1000 | 0x1400) {
        let (existing, tag) = (selected.inputs.clone(), tag.clone());
        keyboard_rows.push(button("Adicionar um teclado", "Adicionar", move || {
            let choices = layouts().iter().filter(|(id, _)| {
                let input = format!("{:04X}:{id}", lcid & 0xFFFF);
                !existing.iter().any(|current| current.eq_ignore_ascii_case(&input))
            }).cloned().collect();
            let tag = powershell_string(&tag);
            choose("Adicionar um teclado", choices, move |id| {
                let input = powershell_string(&format!("{:04X}:{id}", lcid & 0xFFFF));
                edit_language_list(format!(r#"
$item = $items | Where-Object {{ $_.LanguageTag -eq {tag} }} | Select-Object -First 1
if ($null -eq $item) {{ throw 'Language is absent' }}
if ($item.InputMethodTips -notcontains {input}) {{ $item.InputMethodTips.Add({input}) }}
"#));
            });
        }, ""));
    }
    let mut action_rows = Vec::new();
    if index > 0 {
        let tag = powershell_string(&tag);
        action_rows.push(button("Mover para cima", "Mover", move || {
            edit_language_list(format!(r#"
for ($index = 1; $index -lt $items.Count; $index++) {{
    if ($items[$index].LanguageTag -eq {tag}) {{
        $item = $items[$index]
        $items.RemoveAt($index)
        $items.Insert($index - 1, $item)
        break
    }}
}}
"#));
        }, ""));
    }
    let active = active_display_tag();
    if preferences.languages.len() > 1 && !tag.eq_ignore_ascii_case(&active)
        && !tag.eq_ignore_ascii_case(&preferences.display)
        && !selected.inputs.iter().any(|input| input.eq_ignore_ascii_case(&preferences.input))
    {
        let (active, tag) = (powershell_string(&active), powershell_string(&tag));
        action_rows.push(button("Remover idioma", "Remover", move || {
            if wc::confirma("Remover idioma?", "Os teclados deste idioma também serão removidos.") {
                crate::go_back();
                edit_language_list(format!(r#"
$item = $items | Where-Object {{ $_.LanguageTag -eq {tag} }} | Select-Object -First 1
if ($items.Count -le 1 -or {tag} -eq {active} -or (Get-WinUILanguageOverride).Name -eq {tag} -or
    $item.InputMethodTips -contains (Get-WinDefaultInputMethodOverride).InputMethodTip) {{
    throw 'Language is required'
}}
if ($null -ne $item) {{ [void]$items.Remove($item) }}
"#));
            }
        }, ""));
    }
    let mut groups = vec![g(keyboard_rows, "Teclados instalados", "")];
    if !action_rows.is_empty() {
        groups.push(g0(action_rows));
    }
    Page { groups, ..Default::default() }
}

pub(super) fn display_language() -> Page {
    let state = language_state();
    let LanguageState::Ready(preferences) = state else {
        return Page { groups: vec![g0(vec![error_row(state)])], ..Default::default() };
    };
    let tags = installed_display_languages();
    let current = if preferences.display.is_empty() {
        0
    } else {
        tags.iter().position(|tag| tag.eq_ignore_ascii_case(&preferences.display))
            .map_or(-1, |position| position as i32 + 1)
    };
    let choices = std::iter::once(tr("Usar lista de idiomas"))
        .chain(tags.iter().map(|tag| nome_local(tag))).collect();
    let mut menu = popup_v("Idioma de exibição do Windows", choices, move || current, move |index| {
        if index == current {
            return;
        }
        if index == 0 {
            change("Set-WinUILanguageOverride".into(), true);
        } else if let Some(tag) = tags.get(index.saturating_sub(1) as usize) {
            change(format!("Set-WinUILanguageOverride -Language {}", powershell_string(tag)), true);
        }
    });
    menu.literal_value = true;
    Page { groups: vec![g(vec![menu], "", "Este idioma de exibição precisa estar instalado no Windows.")], ..Default::default() }
}

pub(super) fn default_input_row() -> Row {
    let state = language_state();
    let LanguageState::Ready(preferences) = state else { return error_row(state) };
    let options: Vec<_> = preferences.languages.iter().flat_map(|language| {
        language.inputs.iter().map(|input| (input.clone(), format!("{} — {}", language.name, input_name(input))))
    }).collect();
    let active = if preferences.input.is_empty() {
        0
    } else {
        options.iter().position(|(value, _)| value.eq_ignore_ascii_case(&preferences.input))
            .map_or(-1, |index| index as i32 + 1)
    };
    let labels = std::iter::once(tr("Usar lista de idiomas")).chain(options.iter().map(|(_, name)| name.clone())).collect();
    let mut row = popup_v("Método de entrada padrão", labels, move || active, move |index| {
        if index == active {
            return;
        }
        if index == 0 {
            change("Set-WinDefaultInputMethodOverride".into(), false);
        } else if let Some((input, _)) = options.get(index.saturating_sub(1) as usize) {
            let input = powershell_string(input);
            change(format!(r#"
if (@(Get-WinUserLanguageList | ForEach-Object {{ $_.InputMethodTips }}) -notcontains {input}) {{
    throw 'Input is absent'
}}
Set-WinDefaultInputMethodOverride -InputTip {input}
"#), false);
        }
    });
    row.literal_value = true;
    row
}

fn change_format(kind: u32, text: &str) -> bool {
    let value = wz(text);
    unsafe {
        if SetLocaleInfoW(LOCALE_USER_DEFAULT, kind, pc(&value)).is_err() {
            return false;
        }
        let notice = wz("intl");
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0),
            LPARAM(notice.as_ptr() as isize), SMTO_ABORTIFHUNG, 500, None);
    }
    true
}

fn edit_format(label: &'static str, kind: u32, max: usize, allow_empty: bool) -> Row {
    let value = loc(kind);
    button(label, "Alterar", move || {
        crate::ask_text(label, "", "Salvar", false, Rc::new(move |text| {
            if crate::modo_foto() {
                return;
            }
            let valid = (allow_empty || !text.is_empty()) && text.encode_utf16().count() <= max
                && !text.chars().any(char::is_control);
            if !valid || !change_format(kind, &text) {
                app2d::message_box(&tr("O Windows não aceitou este formato."), &tr(label), MB_OK | MB_ICONERROR);
            }
            rebuild();
        }), &value);
    }, &loc(kind))
}

fn digits_format(label: &'static str, kind: u32) -> Row {
    let options = (0..=9).map(|number| number.to_string()).collect();
    popup_v(label, options, move || loc(kind).parse().unwrap_or(2), move |digits| {
        if !crate::modo_foto() && !change_format(kind, &digits.to_string()) {
            app2d::message_box(&tr("O Windows não aceitou este formato."), &tr(label), MB_OK | MB_ICONERROR);
        }
        rebuild();
    })
}

pub(super) fn regional_formats() -> Page {
    let label = "Formato regional";
    Page { groups: vec![
        g0(vec![button(label, "Alterar", || {
            choose("Formato regional", locale_names().to_vec(), |tag| {
                change(format!("Set-Culture -CultureInfo {}", powershell_string(&tag)), false);
            });
        }, &nome_local(&loc(LOCALE_SNAME)))]),
        g(vec![
            edit_format("Separador decimal", LOCALE_SDECIMAL, 3, false),
            edit_format("Separador de milhares", LOCALE_STHOUSAND, 3, true),
            digits_format("Casas decimais", LOCALE_IDIGITS),
        ], "Números", ""),
        g(vec![
            edit_format("Símbolo da moeda", LOCALE_SCURRENCY, 5, false),
            edit_format("Separador decimal", LOCALE_SMONDECIMALSEP, 3, false),
            edit_format("Separador de milhares", LOCALE_SMONTHOUSANDSEP, 3, true),
            digits_format("Casas decimais", LOCALE_ICURRDIGITS),
        ], "Moeda", ""),
        g(vec![
            edit_format("Data longa", LOCALE_SLONGDATE, 79, false),
            edit_format("Hora curta", LOCALE_SSHORTTIME, 79, false),
            edit_format("Hora longa", LOCALE_STIMEFORMAT, 79, false),
        ], "Data e hora", ""),
    ], ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_arguments_do_not_interpolate_user_text() {
        let value = "xO’Brien'$(throw)";
        let encoded = powershell_string(value);
        assert!(!encoded.contains(value));
        let bytes = encoded.split_once("@(").unwrap().1.split_once(')').unwrap().0;
        let bytes: Vec<u8> = bytes.split(',').map(|byte| byte.parse().unwrap()).collect();
        assert_eq!(String::from_utf8(bytes).unwrap(), value);
    }

    #[test]
    fn language_snapshot_keeps_keyboards_and_imes() {
        let sample = r#"{"languages":[{"tag":"ja-JP","name":"Japanese","inputs":["0411:00000411","0411:{lang}{ime}"]}],"display":"","input":"0411:{lang}{ime}"}"#;
        let decoded: LanguagePreferences = serde_json::from_str(sample).unwrap();
        assert_eq!(decoded.languages[0].inputs.len(), 2);
        assert_eq!(decoded.languages[0].inputs[1], decoded.input);
    }
}
