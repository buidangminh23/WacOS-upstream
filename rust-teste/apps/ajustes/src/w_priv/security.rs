use std::sync::Mutex;

use comum::windows::core::{s, w};
use comum::windows::Win32::Foundation::FreeLibrary;
use comum::windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use comum::*;
use serde::Deserialize;

use crate::modelo::*;
use crate::paginas::*;
use crate::w_comum as wc;

const UNAVAILABLE: &str = "Indisponível";
const LOADING: &str = "Consultando o Windows…";
const CHECK_WINDOWS_DRIVE: &str = "Verificar unidade do Windows";
const QUICK_SCAN: &str = "Verificação rápida";

const SECURITY_QUERY: &str = r#"
$ProgressPreference='SilentlyContinue'
$output=@{}
try {
    $status=Get-MpComputerStatus -ErrorAction Stop
    $output.defender=@{
        antivirus=$status.AntivirusEnabled
        real_time=$status.RealTimeProtectionEnabled
        service=$status.AMServiceEnabled
        mode=$status.AMRunningMode
        last_scan=if ($status.QuickScanEndTime -and ([DateTime]$status.QuickScanEndTime).Year -gt 1900) {
            ([DateTime]$status.QuickScanEndTime).ToString('g')
        } else { $null }
    }
} catch {}
try {
    $output.firewall=@{}
    foreach ($profile in (Get-NetFirewallProfile -PolicyStore ActiveStore -ErrorAction Stop)) {
        $output.firewall[$profile.Name.ToString().ToLowerInvariant()]=$profile.Enabled.ToString()
    }
} catch {}
$output | ConvertTo-Json -Compress -Depth 4
"#;

const ENCRYPTION_QUERY: &str = r#"
$ProgressPreference='SilentlyContinue'
try {
    $volumes=@(Get-CimInstance -Namespace 'root\cimv2\Security\MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume -Property DriveLetter,ConversionStatus,ProtectionStatus -ErrorAction Stop |
        Where-Object DriveLetter -Match '^[A-Za-z]:$' |
        ForEach-Object { @{ drive=$_.DriveLetter; conversion=$_.ConversionStatus; protection=$_.ProtectionStatus } })
    @{ state='Ready'; volumes=$volumes } | ConvertTo-Json -Compress -Depth 4
} catch {
    $state=if ($_.CategoryInfo.Category -eq 'PermissionDenied') { 'NeedsAdmin' } else { 'Unavailable' }
    @{ state=$state; volumes=@() } | ConvertTo-Json -Compress
}
"#;

const CHECK_OS_VOLUME: &str = r#"
$ErrorActionPreference='Stop'
$env:PSModulePath=Join-Path $PSHOME 'Modules'
try {
    $drive=([IO.Path]::GetPathRoot($PSHOME)).TrimEnd('\')
    $volume=Get-CimInstance -Namespace 'root\cimv2\Security\MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume -Property DriveLetter,ConversionStatus,ProtectionStatus |
        Where-Object DriveLetter -eq $drive | Select-Object -First 1
    if (!$volume) { exit 20 }
    $conversion=6
    if ($null -ne $volume.ConversionStatus -and $volume.ConversionStatus -in 0..5) { $conversion=$volume.ConversionStatus }
    $protection=2
    if ($null -ne $volume.ProtectionStatus -and $volume.ProtectionStatus -in 0..1) { $protection=$volume.ProtectionStatus }
    exit (100 + 10 * $conversion + $protection)
} catch { exit 20 }
"#;

const START_QUICK_SCAN: &str = r#"
$ErrorActionPreference='Stop'
$env:PSModulePath=Join-Path $PSHOME 'Modules'
try {
    $status=Get-MpComputerStatus
    if (!$status.AMServiceEnabled -or !$status.AntivirusEnabled) { exit 20 }
    Start-MpScan -ScanType QuickScan | Out-Null
    exit 0
} catch { exit 20 }
"#;

const WSC_FIREWALL: u32 = 0x1;
const WSC_ANTIVIRUS: u32 = 0x4;

fn provider_health(result: i32, health: i32) -> &'static str {
    match (result, health) {
        (0, 0) => "Sem alertas",
        (0, 1) => "Não monitorado",
        (0, 2) => "Requer atenção",
        (0, 3) => "Temporariamente desativado",
        _ => UNAVAILABLE,
    }
}

fn read_provider(provider: u32) -> &'static str {
    unsafe {
        let Ok(library) = LoadLibraryExW(w!("wscapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else {
            return UNAVAILABLE;
        };
        let status = GetProcAddress(library, s!("WscGetSecurityProviderHealth")).map_or(UNAVAILABLE, |symbol| {
            let get_health: unsafe extern "system" fn(u32, *mut i32) -> i32 = std::mem::transmute(symbol);
            let mut health = 0;
            let result = get_health(provider, &mut health);
            provider_health(result, health)
        });
        let _ = FreeLibrary(library);
        status
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct SecurityDetails {
    defender: Option<DefenderStatus>,
    firewall: FirewallProfiles,
}

#[derive(Clone, Deserialize)]
struct DefenderStatus {
    antivirus: Option<bool>,
    real_time: Option<bool>,
    service: Option<bool>,
    mode: Option<String>,
    last_scan: Option<String>,
}

#[derive(Clone, Default, Deserialize)]
struct FirewallProfiles {
    domain: Option<String>,
    private: Option<String>,
    public: Option<String>,
}

#[derive(Clone)]
struct SecuritySnapshot {
    antivirus: &'static str,
    firewall: &'static str,
    details: SecurityDetails,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanState {
    Ready,
    Starting,
    Requested,
    Unavailable,
}

static SCAN: Mutex<ScanState> = Mutex::new(ScanState::Ready);
static SECURITY: Mutex<Probe<SecuritySnapshot>> = Mutex::new(Probe::empty());
static ENCRYPTION: Mutex<Probe<EncryptionSnapshot>> = Mutex::new(Probe::empty());

struct Probe<T> {
    value: Option<T>,
    busy: bool,
}

impl<T> Probe<T> {
    const fn empty() -> Self {
        Self { value: None, busy: false }
    }
}

fn load<T: Send + 'static>(probe: &'static Mutex<Probe<T>>, reader: impl FnOnce() -> Option<T> + Send + 'static) {
    if crate::modo_foto() {
        return;
    }
    {
        let mut snapshot = probe.lock().unwrap();
        if snapshot.busy {
            return;
        }
        snapshot.busy = true;
    }
    std::thread::spawn(move || {
        let value = reader();
        {
            let mut snapshot = probe.lock().unwrap();
            if let Some(value) = value {
                snapshot.value = Some(value);
            }
            snapshot.busy = false;
        }
        crate::na_interface(Box::new(crate::rebuild));
    });
}

fn security_status(refresh: bool) -> Option<SecuritySnapshot> {
    let value = SECURITY.lock().unwrap().value.clone();
    if value.is_none() || refresh {
        load(&SECURITY, || Some(SecuritySnapshot {
            antivirus: read_provider(WSC_ANTIVIRUS),
            firewall: read_provider(WSC_FIREWALL),
            details: read_json(SECURITY_QUERY).unwrap_or_default(),
        }));
    }
    value
}

fn read_json<T: serde::de::DeserializeOwned>(script: &str) -> Option<T> {
    serde_json::from_str(&wc::ps_saida(script, 15_000)?).ok()
}

fn refresh_security() {
    security_status(true);
    crate::rebuild();
}

fn start_scan() {
    if crate::modo_foto() {
        return;
    }
    {
        let mut state = SCAN.lock().unwrap();
        if *state == ScanState::Starting {
            return;
        }
        *state = ScanState::Starting;
    }
    crate::rebuild();
    std::thread::spawn(|| {
        *SCAN.lock().unwrap() = match wc::run_elevated_powershell(START_QUICK_SCAN) {
            Some(0) => ScanState::Requested,
            Some(1223) => ScanState::Ready,
            _ => ScanState::Unavailable,
        };
        crate::na_interface(Box::new(refresh_security));
    });
}

fn status(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Ligado",
        Some(false) => "Desligado",
        None => UNAVAILABLE,
    }
}

fn firewall_status(state: Option<&str>) -> &'static str {
    match state {
        Some("True") => status(Some(true)),
        Some("False") => status(Some(false)),
        Some("NotConfigured") => "Não configurado",
        _ => UNAVAILABLE,
    }
}

fn literal(label: &str, text: &str) -> Row {
    let mut row = value_s(label, text);
    row.literal_value = true;
    row
}

pub fn security_page() -> Page {
    let snapshot = security_status(false);
    let mut page = Page::default();
    if let Some(snapshot) = snapshot {
        let firewall = snapshot.firewall;
        page.groups.push(g0(vec![
            value_s("Proteção antivírus", snapshot.antivirus),
            link_v("Firewall", || push_page("Firewall", firewall_page), 0xE83D, C_RED, move || tr(firewall)),
            link("Criptografia do Dispositivo", || push_page("Criptografia do Dispositivo", encryption_page), 0xEDA2, C_GRAY),
        ]));
        let defender = snapshot.details.defender;
        let mut rows = vec![
            value_s("Antivírus Microsoft Defender", status(defender.as_ref().and_then(|info| info.antivirus))),
            value_s("Proteção em tempo real", status(defender.as_ref().and_then(|info| info.real_time))),
        ];
        if let Some(info) = defender.as_ref() {
            if let Some(mode) = info.mode.as_deref().filter(|mode| !mode.is_empty()) {
                rows.push(literal("Modo do Defender", mode));
            }
            if let Some(scan) = info.last_scan.as_deref().filter(|date| !date.is_empty()) {
                rows.push(literal("Última verificação rápida concluída", scan));
            }
        }
        let scan_state = *SCAN.lock().unwrap();
        let feedback = match scan_state {
            ScanState::Ready => "",
            ScanState::Starting => "Solicitando a verificação…",
            ScanState::Requested => "Verificação solicitada ao Microsoft Defender.",
            ScanState::Unavailable => "Não foi possível solicitar a verificação.",
        };
        let mut scan = button(QUICK_SCAN, "Iniciar", start_scan, feedback);
        scan.enabled = scan_state != ScanState::Starting
            && defender.is_some_and(|info| info.antivirus == Some(true) && info.service == Some(true));
        rows.push(scan);
        page.groups.push(g(rows, "Microsoft Defender", ""));
    } else {
        page.groups.push(g0(vec![note(LOADING)]));
    }
    page.groups.push(g0(vec![
        button("Estado da proteção", "Atualizar", refresh_security, ""),
        uri("Abrir Segurança do Windows", "windowsdefender:", 0xE83D, C_BLUE),
    ]));
    page
}

pub fn firewall_page() -> Page {
    let mut page = Page::default();
    if let Some(snapshot) = security_status(false) {
        let firewall = snapshot.details.firewall;
        page.groups.push(g0(vec![
            value_s("Estado do firewall", snapshot.firewall),
            value_s("Perfil de domínio", firewall_status(firewall.domain.as_deref())),
            value_s("Perfil privado", firewall_status(firewall.private.as_deref())),
            value_s("Perfil público", firewall_status(firewall.public.as_deref())),
        ]));
    } else {
        page.groups.push(g0(vec![note(LOADING)]));
    }
    page.groups.push(g0(vec![
        button("Estado da proteção", "Atualizar", refresh_security, ""),
        uri("Abrir Segurança do Windows", "windowsdefender://network", 0xE83D, C_RED),
    ]));
    page
}

#[derive(Clone, Deserialize)]
enum EncryptionState {
    Ready,
    NeedsAdmin,
    Unavailable,
}

#[derive(Clone, Deserialize)]
struct DiskStatus {
    drive: String,
    conversion: Option<u8>,
    protection: Option<u8>,
}

#[derive(Clone, Deserialize)]
struct EncryptionSnapshot {
    state: EncryptionState,
    volumes: Vec<DiskStatus>,
}

fn read_encryption() -> Option<EncryptionSnapshot> {
    Some(read_json(ENCRYPTION_QUERY).unwrap_or(EncryptionSnapshot {
        state: EncryptionState::Unavailable, volumes: Vec::new(),
    }))
}

fn decode_os_volume(result: Option<u32>) -> EncryptionSnapshot {
    let status = result.and_then(|code| code.checked_sub(100)).filter(|code| code / 10 <= 6 && code % 10 <= 2);
    match status {
        Some(status) => EncryptionSnapshot {
            state: EncryptionState::Ready,
            volumes: vec![DiskStatus {
                drive: "Unidade do Windows".into(),
                conversion: Some((status / 10) as u8),
                protection: Some((status % 10) as u8),
            }],
        },
        None => EncryptionSnapshot { state: EncryptionState::Unavailable, volumes: Vec::new() },
    }
}

fn check_os_volume() {
    load(&ENCRYPTION, || {
        let result = wc::run_elevated_powershell(CHECK_OS_VOLUME);
        (result != Some(1223)).then(|| decode_os_volume(result))
    });
    crate::rebuild();
}

fn volume_conversion(value: Option<u8>) -> &'static str {
    match value {
        Some(0) => "Sem criptografia",
        Some(1) => "Criptografado",
        Some(2) => "Criptografia em andamento",
        Some(3) => "Descriptografia em andamento",
        Some(4) => "Criptografia pausada",
        Some(5) => "Descriptografia pausada",
        _ => UNAVAILABLE,
    }
}

fn volume_protection(value: Option<u8>) -> &'static str {
    status(match value {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    })
}

pub fn encryption_page() -> Page {
    let (snapshot, busy) = {
        let current = ENCRYPTION.lock().unwrap();
        (current.value.clone(), current.busy)
    };
    if snapshot.is_none() {
        load(&ENCRYPTION, read_encryption);
    }
    let mut page = Page::default();
    match snapshot {
        Some(EncryptionSnapshot { state: EncryptionState::Ready, mut volumes }) if !volumes.is_empty() => {
            volumes.sort_by(|left, right| left.drive.cmp(&right.drive));
            for volume in volumes {
                page.groups.push(g(vec![
                    value_s("Estado da criptografia", volume_conversion(volume.conversion)),
                    value_s("Proteção do volume", volume_protection(volume.protection)),
                ], &volume.drive, ""));
            }
        }
        Some(EncryptionSnapshot { state: EncryptionState::Ready, .. }) => {
            page.groups.push(g0(vec![note("Nenhuma unidade disponível para o BitLocker.")]));
        }
        Some(EncryptionSnapshot { state: EncryptionState::NeedsAdmin, .. }) => {
            page.groups.push(g0(vec![note("A consulta do BitLocker precisa de permissão de administrador.")]));
        }
        Some(EncryptionSnapshot { state: EncryptionState::Unavailable, .. }) => {
            page.groups.push(g0(vec![note("Estado do BitLocker indisponível.")]));
        }
        None => page.groups.push(g0(vec![note(LOADING)])),
    }
    let mut check = button(CHECK_WINDOWS_DRIVE, "Verificar…", check_os_volume, if busy { LOADING } else { "" });
    check.enabled = !busy;
    page.groups.push(g0(vec![check]));
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_center_unavailable_is_not_reported_as_poor() {
        assert_eq!(provider_health(1, 2), UNAVAILABLE);
        assert_eq!(provider_health(0, 2), "Requer atenção");
        assert_eq!(firewall_status(None), UNAVAILABLE);
    }

    #[test]
    fn encrypted_volume_can_have_protection_off() {
        let result = decode_os_volume(Some(110));
        assert_eq!(volume_conversion(result.volumes[0].conversion), "Criptografado");
        assert_eq!(volume_protection(result.volumes[0].protection), "Desligado");
        assert_eq!(volume_protection(Some(2)), UNAVAILABLE);
        assert!(decode_os_volume(Some(139)).volumes.is_empty());
    }
}
