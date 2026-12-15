use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_ICONWARNING, MB_OK};
use comum::{app2d, tr};
use serde::Deserialize;

use crate::modelo::{Page, Row};
use crate::paginas::{button, g, g0, link_v, note, value_s};
use crate::w_comum::{confirma, ps_saida, run_elevated_powershell, so_windows};
use crate::{na_interface, push, rebuild};

const TITLE: &str = "Recursos Opcionais";
const LOADING: &str = "Lendo os recursos do Windows…";
const APPLYING: &str = "Aplicando a alteração no recurso…";
const FAILED: &str = "Não foi possível ler os recursos do Windows.";
const READ_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$features = @(Get-CimInstance -ClassName Win32_OptionalFeature -Property Name, Caption, InstallState |
    Select-Object Name, Caption, InstallState)
ConvertTo-Json -InputObject $features -Compress
"#;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Feature {
    name: String,
    caption: Option<String>,
    install_state: Option<u32>,
}

impl Feature {
    fn display_name(&self) -> &str {
        self.caption
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or(&self.name)
    }

    fn status(&self) -> &'static str {
        match self.install_state {
            Some(1) => "Ativado",
            Some(2) => "Desativado",
            Some(3) => "Não instalado",
            _ => "Desconhecido",
        }
    }
}

enum Inventory {
    Idle,
    Loading,
    Ready(Arc<Vec<Feature>>),
    Failed,
}

static INVENTORY: Mutex<Inventory> = Mutex::new(Inventory::Idle);
static BUSY: AtomicBool = AtomicBool::new(false);

fn read_inventory() -> Option<Arc<Vec<Feature>>> {
    let output = ps_saida(READ_SCRIPT, 30_000)?;
    let mut features: Vec<Feature> = serde_json::from_str(&output).ok()?;
    features.sort_by_cached_key(|item| item.display_name().to_lowercase());
    Some(Arc::new(features))
}

fn refresh() {
    {
        let mut state = INVENTORY.lock().unwrap();
        if matches!(*state, Inventory::Loading) {
            return;
        }
        *state = Inventory::Loading;
    }
    std::thread::spawn(|| {
        let result = read_inventory();
        *INVENTORY.lock().unwrap() = result.map_or(Inventory::Failed, Inventory::Ready);
        na_interface(Box::new(rebuild));
    });
}

fn valid_feature_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 260
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn action_script(name: &str, enable: bool) -> Option<String> {
    if !valid_feature_name(name) {
        return None;
    }
    let (cmd, previous, desired, pending) = if enable {
        (
            "Enable-WindowsOptionalFeature",
            "Disabled",
            "Enabled",
            "EnablePending",
        )
    } else {
        (
            "Disable-WindowsOptionalFeature",
            "Enabled",
            "Disabled",
            "DisablePending",
        )
    };
    Some(format!(
        r#"
$ErrorActionPreference = 'Stop'
try {{
    $name = '{name}'
    $before = @(Get-WindowsOptionalFeature -Online -FeatureName $name -ErrorAction Stop)
    if ($before.Count -ne 1 -or $before[0].FeatureName -ine $name) {{ exit 1 }}
    $state = $before[0].State.ToString()
    if ($state -eq '{desired}') {{ exit 0 }}
    if ($state -eq '{pending}') {{ exit 3010 }}
    if ($state -ne '{previous}') {{ exit 1 }}
    $operation = {cmd} -Online -FeatureName $name -NoRestart -ErrorAction Stop
    $after = @(Get-WindowsOptionalFeature -Online -FeatureName $name -ErrorAction Stop)
    if ($after.Count -ne 1 -or $after[0].FeatureName -ine $name) {{ exit 1 }}
    $state = $after[0].State.ToString()
    if ($state -eq '{pending}') {{ exit 3010 }}
    if ($state -ne '{desired}') {{ exit 1 }}
    if ($operation.RestartNeeded) {{ exit 3010 }}
    exit 0
}} catch {{ exit 1 }}
"#
    ))
}

fn apply(feature: &Feature, enable: bool) {
    let Some(script) = action_script(&feature.name, enable) else {
        return;
    };
    let title = if enable {
        "Ativar recurso?"
    } else {
        "Desativar recurso?"
    };
    if !confirma(
        title,
        &format!(
            "{}\n\n{}",
            feature.display_name(),
            tr("O Windows pode solicitar uma reinicialização para terminar.")
        ),
    ) {
        return;
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    rebuild();
    std::thread::spawn(move || {
        let response = run_elevated_powershell(&script);
        let inventory = read_inventory();
        *INVENTORY.lock().unwrap() = inventory.map_or(Inventory::Failed, Inventory::Ready);
        BUSY.store(false, Ordering::Release);
        na_interface(Box::new(move || {
            if response != Some(1223) {
                let (text, style) = match response {
                    Some(0) => ("Recurso atualizado.", MB_ICONINFORMATION),
                    Some(3010) => (
                        "Reinicie o Windows para terminar de aplicar a alteração.",
                        MB_ICONINFORMATION,
                    ),
                    _ => (
                        "Não foi possível confirmar a alteração no recurso.",
                        MB_ICONWARNING,
                    ),
                };
                app2d::message_box(&tr(text), &tr(TITLE), MB_OK | style);
            }
            rebuild();
        }));
    });
}

fn feature_detail(name: &str) -> Page {
    let mut page = Page::default();
    let feature = match &*INVENTORY.lock().unwrap() {
        Inventory::Ready(features) => features.iter().find(|entry| entry.name == name).cloned(),
        _ => None,
    };
    let Some(feature) = feature else {
        page.groups.push(g0(vec![note(FAILED)]));
        return page;
    };
    let mut label = value_s("Nome", feature.display_name());
    label.literal_value = true;
    let mut identifier = value_s("Identificador", &feature.name);
    identifier.literal_value = true;
    page.groups.push(g0(vec![
        label,
        identifier,
        value_s("Status", feature.status()),
    ]));
    if BUSY.load(Ordering::Acquire) {
        page.groups.push(g0(vec![note(APPLYING)]));
    } else if valid_feature_name(&feature.name) && matches!(feature.install_state, Some(1 | 2)) {
        let enable = feature.install_state == Some(2);
        let action = if enable {
            "Ativar recurso"
        } else {
            "Desativar recurso"
        };
        page.groups.push(g0(vec![button(
            action,
            "Aplicar",
            move || apply(&feature, enable),
            "",
        )]));
    }
    page
}

fn feature_row(feature: &Feature) -> Row {
    let name = feature.name.clone();
    let title = feature.display_name().to_owned();
    let status = feature.status();
    link_v(
        feature.display_name(),
        move || {
            let name = name.clone();
            push(&title, Rc::new(move || feature_detail(&name)));
        },
        0,
        0,
        move || tr(status),
    )
}

pub fn optional_features() -> Page {
    if matches!(*INVENTORY.lock().unwrap(), Inventory::Idle) {
        refresh();
    }
    let mut page = Page::default();
    let state = INVENTORY.lock().unwrap();
    let busy = BUSY.load(Ordering::Acquire);
    match &*state {
        Inventory::Ready(features) => {
            if !busy {
                page.groups.push(g0(vec![button(
                    "Lista de recursos",
                    "Atualizar",
                    || {
                        refresh();
                        rebuild();
                    },
                    "",
                )]));
            }
            page.groups.push(g(
                features.iter().map(feature_row).collect(),
                "Componentes do Windows",
                "",
            ));
        }
        Inventory::Idle | Inventory::Loading => {
            page.groups.push(g0(vec![note(LOADING)]));
        }
        Inventory::Failed => {
            page.groups.push(g0(vec![
                note(FAILED),
                button(
                    "Lista de recursos",
                    "Atualizar",
                    || {
                        refresh();
                        rebuild();
                    },
                    "",
                ),
            ]));
        }
    }
    page.groups.push(g0(vec![so_windows(
        "Recursos sob demanda",
        "ms-settings:optionalfeatures",
        "",
    )]));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_a_named_component_and_verifies_without_restarting() {
        let enable = action_script("Example-Client", true).unwrap();
        assert!(
            enable.contains("Enable-WindowsOptionalFeature -Online -FeatureName $name -NoRestart")
        );
        assert!(enable.contains("EnablePending"));
        assert!(!enable.contains(" -All"));
        assert_eq!(
            enable
                .matches("Get-WindowsOptionalFeature -Online -FeatureName $name")
                .count(),
            2
        );
        let disable = action_script("Example-Client", false).unwrap();
        assert!(disable
            .contains("Disable-WindowsOptionalFeature -Online -FeatureName $name -NoRestart"));
        assert!(!disable.contains(" -Remove"));
        assert!(action_script("Example*", true).is_none());
        assert!(action_script("Example';exit 0", true).is_none());
    }
}
