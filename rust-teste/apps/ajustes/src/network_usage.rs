use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use comum::windows::core::Result;
use comum::windows::Foundation::DateTime;
use comum::windows::Networking::Connectivity::{
    DataUsageGranularity, NetworkInformation, NetworkUsageStates,
};
use comum::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use crate::modelo::Page;
use crate::paginas::{button, g, g0, note, value_s};
use crate::storage::display_size;

const TICKS_PER_SECOND: i64 = 10_000_000;
const WINDOWS_EPOCH_OFFSET: i64 = 11_644_473_600;
const WINDOW_TICKS: i64 = 30 * 24 * 60 * 60 * TICKS_PER_SECOND;

struct ProfileUsage {
    name: String,
    received: u64,
    sent: u64,
}

enum UsageState {
    Idle,
    Loading,
    Ready(Vec<ProfileUsage>),
    Failed,
}

static USAGE: Mutex<UsageState> = Mutex::new(UsageState::Idle);

fn read_usage() -> Result<Vec<ProfileUsage>> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = (elapsed.as_secs() as i64 + WINDOWS_EPOCH_OFFSET) * TICKS_PER_SECOND;
    let start = DateTime {
        UniversalTime: now - WINDOW_TICKS,
    };
    let end = DateTime { UniversalTime: now };
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    let mut usage = Vec::new();
    let mut failure = None;
    for profile in profiles {
        let Ok(name) = profile.ProfileName() else {
            continue;
        };
        let entries = match profile
            .GetNetworkUsageAsync(
                start,
                end,
                DataUsageGranularity::Total,
                NetworkUsageStates::default(),
            )
            .and_then(|operation| operation.get())
        {
            Ok(entries) => entries,
            Err(error) => {
                failure = Some(error);
                continue;
            }
        };
        if entries.Size()? == 0 {
            continue;
        }
        let mut received = 0u64;
        let mut sent = 0u64;
        for entry in entries {
            received = received.saturating_add(entry.BytesReceived()?);
            sent = sent.saturating_add(entry.BytesSent()?);
        }
        usage.push(ProfileUsage {
            name: name.to_string_lossy(),
            received,
            sent,
        });
    }
    if usage.is_empty() {
        if let Some(error) = failure {
            return Err(error);
        }
    }
    usage.sort_by_key(|profile| std::cmp::Reverse(profile.received.saturating_add(profile.sent)));
    Ok(usage)
}

fn refresh() {
    {
        let mut state = USAGE.lock().unwrap();
        if matches!(*state, UsageState::Loading) {
            return;
        }
        *state = UsageState::Loading;
    }
    crate::redraw();
    std::thread::spawn(|| {
        *USAGE.lock().unwrap() = load_usage();
        crate::na_interface(Box::new(crate::rebuild));
    });
}

fn load_usage() -> UsageState {
    let result = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .and_then(|()| {
                let result = read_usage();
                CoUninitialize();
                result
            })
    };
    result.map_or(UsageState::Failed, UsageState::Ready)
}

pub(crate) fn page() -> Page {
    let idle = matches!(*USAGE.lock().unwrap(), UsageState::Idle);
    if idle {
        if crate::modo_foto() {
            let snapshot = std::thread::spawn(load_usage)
                .join()
                .unwrap_or(UsageState::Failed);
            *USAGE.lock().unwrap() = snapshot;
        } else {
            refresh();
        }
    }
    let mut page = Page::default();
    let state = USAGE.lock().unwrap();
    match &*state {
        UsageState::Idle | UsageState::Loading => {
            page.groups.push(g0(vec![note("Carregando uso de dados…")]));
            return page;
        }
        UsageState::Failed => {
            page.groups.push(g0(vec![note(
                "Não foi possível ler o uso de dados do Windows.",
            )]));
        }
        UsageState::Ready(profiles) if profiles.is_empty() => {
            page.groups.push(g0(vec![note(
                "Nenhum uso de dados registrado nos últimos 30 dias.",
            )]));
        }
        UsageState::Ready(profiles) => {
            page.groups.push(g0(vec![note("Últimos 30 dias")]));
            for profile in profiles {
                let mut received = value_s("Recebidos", &display_size(profile.received));
                let mut sent = value_s("Enviados", &display_size(profile.sent));
                received.literal_value = true;
                sent.literal_value = true;
                page.groups.push(g(vec![received, sent], &profile.name, ""));
            }
        }
    }
    page.groups.push(g0(vec![button(
        "Uso de Dados",
        "Recarregar uso",
        || {
            refresh();
            crate::rebuild();
        },
        "",
    )]));
    page
}
