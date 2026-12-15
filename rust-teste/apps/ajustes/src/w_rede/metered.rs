use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use comum::windows::core::{w, GUID};
use comum::windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkCostType, NetworkInformation,
};
use comum::windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use comum::windows::Win32::NetworkManagement::WiFi::*;
use comum::windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use comum::windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use comum::windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use comum::windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, SW_HIDE};
use comum::{app2d, from_w, pc, tr, wz};

use super::{detalhe_de, Detalhe};
use crate::modelo::Row;
use crate::paginas::{note, toggle};
use crate::w_comum::confirma;

const LABEL: &str = "Conexão limitada";
static APPLYING: AtomicBool = AtomicBool::new(false);

fn active_profile(interface: &GUID) -> Option<String> {
    unsafe {
        let mut handle = HANDLE::default();
        let mut version = 0;
        if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 {
            return None;
        }
        let mut size = 0;
        let mut data = std::ptr::null_mut::<c_void>();
        let status = WlanQueryInterface(
            handle,
            interface,
            wlan_intf_opcode_current_connection,
            None,
            &mut size,
            &mut data,
            None,
        );
        let profile = if status == 0
            && !data.is_null()
            && size as usize >= size_of::<WLAN_CONNECTION_ATTRIBUTES>()
        {
            let connection = &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
            let length = connection
                .strProfileName
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(connection.strProfileName.len());
            if connection.isState == wlan_interface_state_connected && length > 0 {
                String::from_utf16(&connection.strProfileName[..length]).ok()
            } else {
                None
            }
        } else {
            None
        };
        if !data.is_null() {
            WlanFreeMemory(data);
        }
        let _ = WlanCloseHandle(handle, None);
        profile
    }
}

fn effective_cost(interface: &GUID) -> Option<NetworkCostType> {
    let profiles = NetworkInformation::GetConnectionProfiles().ok()?;
    let mut costs = profiles.into_iter().filter_map(|profile| {
        if profile.NetworkAdapter().ok()?.NetworkAdapterId().ok()? == *interface
            && profile.IsWlanConnectionProfile().ok()?
            && profile.GetNetworkConnectivityLevel().ok()? != NetworkConnectivityLevel::None
        {
            profile.GetConnectionCost().ok()?.NetworkCostType().ok()
        } else {
            None
        }
    });
    let cost = costs.next()?;
    costs.all(|other| other == cost).then_some(cost)
}

fn argument(key: &str, value: &str) -> Option<String> {
    if value.trim() != value
        || value.is_empty()
        || value.contains(|c: char| c == '"' || c.is_control())
    {
        return None;
    }
    let trailing_backslashes = value.len() - value.trim_end_matches('\\').len();
    Some(format!(
        "\"{key}={value}{}\"",
        "\\".repeat(trailing_backslashes)
    ))
}

fn apply(interface: GUID, alias: &str, profile: &str, enabled: bool) -> bool {
    let Some(alias_arg) = argument("interface", alias) else {
        return false;
    };
    let Some(profile_arg) = argument("name", profile) else {
        return false;
    };
    let still_selected = detalhe_de(alias).is_some_and(|adapter| {
        adapter.wifi && adapter.up && adapter.interface_guid == Some(interface)
    }) && active_profile(&interface).as_deref() == Some(profile);
    if !still_selected {
        return false;
    }
    let (parameter, expected) = if enabled {
        ("fixed", NetworkCostType::Fixed)
    } else {
        ("unrestricted", NetworkCostType::Unrestricted)
    };
    if effective_cost(&interface) == Some(expected) {
        return true;
    }
    let params = wz(&format!(
        "wlan set profileparameter {profile_arg} {alias_arg} cost={parameter}"
    ));
    let ok = unsafe {
        let mut system = [0u16; 260];
        let len = GetSystemDirectoryW(Some(&mut system)) as usize;
        if len == 0 || len >= system.len() {
            return false;
        }
        let executable = wz(&format!("{}\\netsh.exe", from_w(&system[..len])));
        let mut launch = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: pc(&executable),
            lpParameters: pc(&params),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut launch).is_err() || launch.hProcess.is_invalid() {
            return false;
        }
        let mut code = 0;
        let result = WaitForSingleObject(launch.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(launch.hProcess, &mut code).is_ok()
            && code == 0;
        let _ = CloseHandle(launch.hProcess);
        result
    };
    if !ok {
        return false;
    }
    for _ in 0..10 {
        if active_profile(&interface).as_deref() != Some(profile) {
            return false;
        }
        if effective_cost(&interface) == Some(expected) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn start(interface: GUID, alias: String, profile: String, enabled: bool) {
    if !confirma(
        "Mudar a conexão limitada?",
        "A configuração afeta o uso de dados neste perfil Wi-Fi.",
    ) {
        crate::rebuild();
        return;
    }
    if APPLYING.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::rebuild();
    std::thread::spawn(move || {
        let success = unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
                let result = apply(interface, &alias, &profile, enabled);
                CoUninitialize();
                result
            } else {
                false
            }
        };
        APPLYING.store(false, Ordering::Release);
        crate::na_interface(Box::new(move || {
            if !success {
                app2d::message_box(
                    &tr("Não foi possível confirmar a alteração da conexão limitada."),
                    &tr(LABEL),
                    MB_OK | MB_ICONWARNING,
                );
            }
            crate::rebuild();
        }));
    });
}

pub(super) fn row(adapter: &Detalhe) -> Option<Row> {
    if !adapter.wifi || !adapter.up {
        return None;
    }
    let interface = adapter.interface_guid?;
    if APPLYING.load(Ordering::Acquire) {
        return Some(note("Aplicando a configuração de conexão limitada…"));
    }
    let profile = active_profile(&interface)?;
    argument("name", &profile)?;
    argument("interface", &adapter.nome)?;
    let on = match effective_cost(&interface)? {
        NetworkCostType::Fixed | NetworkCostType::Variable => true,
        NetworkCostType::Unrestricted => false,
        _ => return None,
    };
    let alias = adapter.nome.clone();
    Some(toggle(
        LABEL,
        move || on,
        move |enabled| start(interface, alias.clone(), profile.clone(), enabled),
        "",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_netsh_arguments_keep_spaces_and_guard_quotes() {
        assert_eq!(
            argument("name", "Wi-Fi cổng 1").as_deref(),
            Some("\"name=Wi-Fi cổng 1\"")
        );
        assert_eq!(
            argument("interface", "Wi-Fi 2").as_deref(),
            Some("\"interface=Wi-Fi 2\"")
        );
        assert_eq!(
            argument("name", "ending\\").as_deref(),
            Some("\"name=ending\\\\\"")
        );
        assert!(argument("name", "x\" interface=y").is_none());
        assert!(argument("name", "x\r\ny").is_none());
    }
}
