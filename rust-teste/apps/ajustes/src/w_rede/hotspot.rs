use std::sync::Mutex;

use comum::windows::Foundation::AsyncStatus;
use comum::windows::Networking::Connectivity::NetworkInformation;
use comum::windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus,
    TetheringOperationalState,
};
use comum::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};

use super::*;

const TITLE: &str = "Compartilhamento de Internet";
const READ_ERROR: &str = "Não foi possível consultar o ponto de acesso.";
const ACTION_ERROR: &str = "O Windows não conseguiu iniciar ou parar o ponto de acesso.";

#[derive(Clone, Copy)]
enum HotspotState {
    Idle,
    Busy,
    Unavailable(&'static str),
    Ready { state: TetheringOperationalState, clients: Option<u32>, capacity: Option<u32> },
}

static HOTSPOT: Mutex<HotspotState> = Mutex::new(HotspotState::Idle);

fn manager() -> std::result::Result<NetworkOperatorTetheringManager, &'static str> {
    let profile = NetworkInformation::GetInternetConnectionProfile()
        .map_err(|_| "Nenhuma conexão de Internet disponível para compartilhar.")?;
    let capability = NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&profile)
        .map_err(|_| READ_ERROR)?;
    match capability {
        TetheringCapability::Enabled => (),
        TetheringCapability::DisabledByGroupPolicy => {
            return Err("O compartilhamento de Internet está bloqueado por uma política do Windows.");
        }
        TetheringCapability::DisabledByHardwareLimitation => {
            return Err("O hardware não oferece suporte ao ponto de acesso.");
        }
        _ => return Err("O Windows não permite compartilhar esta conexão."),
    }
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile)
        .map_err(|_| "O Windows não permite compartilhar esta conexão.")
}

fn snapshot() -> HotspotState {
    let manager = match manager() {
        Ok(manager) => manager,
        Err(message) => return HotspotState::Unavailable(message),
    };
    match manager.TetheringOperationalState() {
        Ok(state) => HotspotState::Ready {
            state,
            clients: manager.ClientCount().ok(),
            capacity: manager.MaxClientCount().ok(),
        },
        Err(_) => HotspotState::Unavailable(READ_ERROR),
    }
}

fn change(start: bool) -> std::result::Result<(), &'static str> {
    let manager = manager()?;
    let current = manager.TetheringOperationalState().map_err(|_| ACTION_ERROR)?;
    let target = if start { TetheringOperationalState::On } else { TetheringOperationalState::Off };
    if current == target {
        return Ok(());
    }
    if current != TetheringOperationalState::On && current != TetheringOperationalState::Off {
        return Err(ACTION_ERROR);
    }
    let operation = if start { manager.StartTetheringAsync() } else { manager.StopTetheringAsync() }
        .map_err(|_| ACTION_ERROR)?;
    let timeout = std::time::Instant::now() + std::time::Duration::from_secs(45);
    while operation.Status().map_err(|_| ACTION_ERROR)? == AsyncStatus::Started {
        if std::time::Instant::now() >= timeout {
            let _ = operation.Cancel();
            return Err(ACTION_ERROR);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let status = operation.GetResults().and_then(|result| result.Status()).map_err(|_| ACTION_ERROR)?;
    match status {
        TetheringOperationStatus::Success => Ok(()),
        TetheringOperationStatus::AlreadyOn if start => Ok(()),
        TetheringOperationStatus::WiFiDeviceOff => Err("O Windows precisa de Wi-Fi ativo para ligar o ponto de acesso."),
        _ => Err(ACTION_ERROR),
    }
}

fn desktop_worker(request: Option<bool>) -> (HotspotState, Option<&'static str>) {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return (HotspotState::Unavailable(READ_ERROR), request.map(|_| ACTION_ERROR));
    }
    let error = request.and_then(|start| change(start).err());
    let state = snapshot();
    unsafe { CoUninitialize() };
    (state, error)
}

fn refresh(request: Option<bool>) {
    if crate::modo_foto() {
        return;
    }
    {
        let mut state = HOTSPOT.lock().unwrap();
        if matches!(*state, HotspotState::Busy) {
            return;
        }
        *state = HotspotState::Busy;
    }
    std::thread::spawn(move || {
        let (state, error) = desktop_worker(request);
        *HOTSPOT.lock().unwrap() = state;
        crate::na_interface(Box::new(move || {
            rebuild();
            if let Some(error) = error {
                app2d::message_box(&tr(error), &tr(TITLE), MB_OK | MB_ICONERROR);
            }
        }));
    });
}

pub(super) fn page() -> Page {
    let initial = matches!(*HOTSPOT.lock().unwrap(), HotspotState::Idle);
    if initial {
        if crate::modo_foto() {
            let state = std::thread::spawn(|| desktop_worker(None).0).join()
                .unwrap_or(HotspotState::Unavailable(READ_ERROR));
            *HOTSPOT.lock().unwrap() = state;
        } else {
            refresh(None);
        }
    }
    let mut page = Page::default();
    let state = *HOTSPOT.lock().unwrap();
    match state {
        HotspotState::Idle | HotspotState::Busy => {
            page.groups.push(g0(vec![note("Carregando o ponto de acesso…")]));
            return page;
        }
        HotspotState::Unavailable(message) => page.groups.push(g0(vec![note(message)])),
        HotspotState::Ready { state, clients, capacity } => {
            let mut rows = Vec::new();
            if state == TetheringOperationalState::On || state == TetheringOperationalState::Off {
                let enabled = state == TetheringOperationalState::On;
                rows.push(toggle("Hotspot móvel", move || enabled, |start| {
                    refresh(Some(start));
                    rebuild();
                }, ""));
                if enabled {
                    if let Some(clients) = clients {
                        let count = capacity.filter(|limit| *limit > 0)
                            .map_or_else(|| clients.to_string(), |limit| format!("{clients} / {limit}"));
                        rows.push(value_s("Dispositivos conectados", &count));
                    }
                }
            } else {
                rows.push(note(if state == TetheringOperationalState::InTransition {
                    "Carregando o ponto de acesso…"
                } else {
                    READ_ERROR
                }));
            }
            page.groups.push(g0(rows));
        }
    }
    page.groups.push(g0(vec![button("Atualizar estado", "Atualizar", || {
        refresh(None);
        rebuild();
    }, "")]));
    page
}
