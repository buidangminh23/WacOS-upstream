use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use comum::windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use comum::windows::Win32::UI::Shell::FOLDERID_RoamingAppData;
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
use serde::Deserialize;

use super::*;

const READ_VPN: &str = r#"
$ErrorActionPreference = 'Stop'
function Read-VpnProfiles([switch]$AllUsers) {
    Get-VpnConnection -AllUserConnection:$AllUsers | ForEach-Object {
        @{name=[string]$_.Name; state=[string]$_.ConnectionStatus; tunnel=[string]$_.TunnelType}
    }
}
$user = @(Read-VpnProfiles)
try { $shared = @(Read-VpnProfiles -AllUsers) } catch { $shared = $null }
ConvertTo-Json -InputObject @{user=$user; shared=$shared} -Depth 4 -Compress
"#;

#[derive(Clone, Deserialize)]
struct VpnProfile {
    name: String,
    state: String,
    tunnel: String,
}

#[derive(Clone, Deserialize)]
struct VpnProfiles {
    user: Vec<VpnProfile>,
    shared: Option<Vec<VpnProfile>>,
}

#[derive(Clone)]
enum VpnState {
    Idle,
    Loading,
    Ready(VpnProfiles),
    Unavailable,
}

static VPN_STATE: Mutex<VpnState> = Mutex::new(VpnState::Idle);
static DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

fn read_profiles() -> VpnState {
    wc::ps_saida(READ_VPN, 12_000)
        .and_then(|output| serde_json::from_str(output.trim()).ok())
        .map_or(VpnState::Unavailable, VpnState::Ready)
}

fn refresh() {
    let mut state = VPN_STATE.lock().unwrap();
    if matches!(*state, VpnState::Loading) {
        return;
    }
    *state = VpnState::Loading;
    drop(state);
    std::thread::spawn(|| {
        *VPN_STATE.lock().unwrap() = read_profiles();
        crate::na_interface(Box::new(rebuild));
    });
}

fn safe_entry(name: &str) -> bool {
    !name.trim().is_empty() && !name.starts_with('-') && !name.contains('"')
        && !name.chars().any(char::is_control)
}

fn rasphone() -> Option<PathBuf> {
    let mut dir = [0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(Some(&mut dir)) } as usize;
    if length == 0 || length >= dir.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&dir[..length])).join("rasphone.exe"))
}

fn launch_profile(name: String) {
    if crate::modo_foto() || !safe_entry(&name) || DIALOG_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let result = rasphone().and_then(|exe| {
        let directory = crate::sistema::known_folder(&FOLDERID_RoamingAppData)?;
        let phonebook = PathBuf::from(directory).join("Microsoft/Network/Connections/Pbk/rasphone.pbk");
        if !phonebook.is_file() {
            return None;
        }
        Command::new(exe).arg("-d").arg(name).arg("-f").arg(phonebook).spawn().ok()
    });
    if let Some(mut process) = result {
        std::thread::spawn(move || {
            let _ = process.wait();
            refresh();
            DIALOG_OPEN.store(false, Ordering::Release);
        });
    } else {
        DIALOG_OPEN.store(false, Ordering::Release);
        app2d::message_box(&tr("Não foi possível abrir a conexão VPN."), &tr("VPN"), MB_OK | MB_ICONERROR);
    }
}

fn profile_rows(profiles: Vec<VpnProfile>, allow_connect: bool) -> Vec<Row> {
    profiles.into_iter().map(|profile| {
        let status = tr(match profile.state.as_str() {
            "Connected" => "Conectado",
            "Connecting" => "Conectando…",
            "Disconnected" => "Desconectado",
            _ => "Indisponível",
        });
        let detail = if profile.tunnel.is_empty() { status } else { format!("{status} · {}", profile.tunnel) };
        if allow_connect && profile.state == "Disconnected" && safe_entry(&profile.name) {
            let name = profile.name.clone();
            button(&profile.name, "Conectar", move || launch_profile(name.clone()), &detail)
        } else {
            let mut row = value_s(&profile.name, &detail);
            row.literal_value = true;
            row
        }
    }).collect()
}

pub(super) fn page() -> Page {
    let state = VPN_STATE.lock().unwrap().clone();
    if matches!(state, VpnState::Idle) && !crate::modo_foto() {
        refresh();
    }
    let mut page = Page::default();
    let update = || button("Atualizar conexões", "Atualizar", || { refresh(); rebuild(); }, "");
    match state {
        VpnState::Ready(profiles) => {
            let user = profile_rows(profiles.user, true);
            let shared = profiles.shared.map(|profiles| profile_rows(profiles, false));
            if !user.is_empty() {
                page.groups.push(g(user, "VPN deste usuário", ""));
            }
            match shared {
                Some(rows) if !rows.is_empty() => page.groups.push(g(rows, "VPN de todos os usuários", "")),
                None => page.groups.push(g0(vec![note("Não foi possível listar as VPNs de todos os usuários.")])),
                _ => {}
            }
            if page.groups.is_empty() {
                page.groups.push(g0(vec![note("Nenhuma VPN do Windows configurada.")]));
            }
            page.groups.push(g0(vec![update()]));
        }
        VpnState::Unavailable => page.groups.push(g0(vec![
            note("Não foi possível listar as conexões VPN do Windows."),
            update(),
        ])),
        _ => page.groups.push(g0(vec![note("Carregando conexões VPN…")])),
    }
    page
}
