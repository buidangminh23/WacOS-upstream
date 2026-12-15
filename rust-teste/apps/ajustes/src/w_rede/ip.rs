use std::cell::RefCell;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use comum::windows::core::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use comum::windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use comum::windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use comum::windows::Win32::UI::Shell::*;
use comum::windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, SW_HIDE};
use comum::*;

use crate::modelo::*;
use crate::paginas::*;
use crate::w_comum as wc;

use super::Detalhe;

const TITLE: &str = "Configuração de rede";
const IPV4_TITLE: &str = "Atribuição de IPv4";
const DNS_TITLE: &str = "Atribuição de DNS";
const CONFIRM_TEXT: &str = "A alteração pode interromper a conexão. O Windows pedirá permissão de administrador.";
static APPLYING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Default)]
struct Ipv4Draft {
    automatic: bool,
    address: String,
    prefix: String,
    gateway: String,
}

#[derive(Debug, PartialEq, Eq)]
struct StaticIpv4 {
    address: Ipv4Addr,
    prefix: u8,
    gateway: Option<Ipv4Addr>,
}

fn parse_ipv4(draft: &Ipv4Draft) -> Option<StaticIpv4> {
    let address: Ipv4Addr = draft.address.trim().parse().ok()?;
    let prefix: u8 = draft.prefix.trim().parse().ok()?;
    if prefix > 32 || !usable_interface_address(address) {
        return None;
    }
    let host_mask = u32::MAX.checked_shr(u32::from(prefix)).unwrap_or_default();
    let address_bits = u32::from(address);
    let network = address_bits & !host_mask;
    let has_reserved_hosts = prefix <= 30;
    if has_reserved_hosts && (address_bits == network || address_bits == network | host_mask) {
        return None;
    }
    let gateway = if draft.gateway.trim().is_empty() {
        None
    } else {
        let gateway: Ipv4Addr = draft.gateway.trim().parse().ok()?;
        let gateway_bits = u32::from(gateway);
        if !usable_interface_address(gateway) || gateway == address || gateway_bits & !host_mask != network
            || (has_reserved_hosts && (gateway_bits == network || gateway_bits == network | host_mask))
        {
            return None;
        }
        Some(gateway)
    };
    Some(StaticIpv4 { address, prefix, gateway })
}

fn usable_interface_address(ip: Ipv4Addr) -> bool {
    let first = ip.octets()[0];
    first != 0 && first != 127 && first < 224
}

fn parse_dns(text: &str, ipv6: bool) -> Option<Vec<IpAddr>> {
    let mut servers = Vec::new();
    for part in text.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|part| !part.is_empty()) {
        let address: IpAddr = part.parse().ok()?;
        if address.is_ipv6() != ipv6 || address.is_unspecified() || address.is_multicast()
            || address == IpAddr::V4(Ipv4Addr::BROADCAST) || servers.contains(&address)
        {
            return None;
        }
        servers.push(address);
    }
    (!servers.is_empty()).then_some(servers)
}

pub(super) fn rows(adapter: &Detalhe) -> Vec<Row> {
    let ipv4 = adapter.clone();
    let dns = adapter.clone();
    let mut rows = Vec::new();
    if adapter.ipv4_enabled {
        rows.push(link_v(IPV4_TITLE, move || {
            let adapter = ipv4.clone();
            let initial = Ipv4Draft {
                automatic: adapter.dhcp,
                address: adapter.ipv4.first().cloned().unwrap_or_default(),
                prefix: adapter.ipv4_prefix.map(|prefix| prefix.to_string()).unwrap_or_default(),
                gateway: adapter.gateway.iter().find(|gateway| gateway.parse::<Ipv4Addr>().is_ok()).cloned().unwrap_or_default(),
            };
            let draft = Rc::new(RefCell::new(initial));
            crate::push(IPV4_TITLE, Rc::new(move || ipv4_page(&adapter, &draft)));
        }, 0xE774, C_BLUE, {
            let automatic = adapter.dhcp;
            move || tr(if automatic { "Usando DHCP" } else { "Manualmente" })
        }));
    }
    rows.push(link(DNS_TITLE, move || {
        let adapter = dns.clone();
        crate::push(DNS_TITLE, Rc::new(move || dns_page(&adapter)));
    }, 0xE774, C_BLUE));
    rows
}

fn ipv4_page(adapter: &Detalhe, draft: &Rc<RefCell<Ipv4Draft>>) -> Page {
    let Some(active) = super::detalhe_de(&adapter.nome).filter(|current| current.interface_guid == adapter.interface_guid) else {
        return Page { groups: vec![g0(vec![note("Adaptador não encontrado.")])], ..Default::default() };
    };
    let current = draft.borrow().clone();
    let selected = Rc::clone(draft);
    let changed = Rc::clone(draft);
    let mut rows = vec![
        value_s("IPv4 em uso", if active.dhcp { "Usando DHCP" } else { "Manualmente" }),
        popup("Configurar IPv4", &["Usando DHCP", "Manualmente"],
            move || i32::from(!selected.borrow().automatic),
            move |index| {
                changed.borrow_mut().automatic = index == 0;
                crate::rebuild();
            }),
    ];
    if !current.automatic {
        rows.extend([
            draft_field(draft, "Endereço IPv4", "Por exemplo: 192.168.1.20", &current.address, |draft| &mut draft.address),
            draft_field(draft, "Comprimento do prefixo", "Número entre 0 e 32. Por exemplo: 24", &current.prefix, |draft| &mut draft.prefix),
            draft_field(draft, "Gateway padrão", "Deixe em branco para configurar sem gateway.", &current.gateway, |draft| &mut draft.gateway),
        ]);
    }
    let draft = Rc::clone(draft);
    rows.push(button(IPV4_TITLE, "Aplicar", move || {
        let changed = draft.borrow().clone();
        let parameters = if changed.automatic {
            "$wanted=$null".to_string()
        } else {
            let Some(ipv4) = parse_ipv4(&changed) else {
                alert("Confira o endereço IPv4, o prefixo e o gateway da mesma sub-rede.");
                return;
            };
            let gateway = ipv4.gateway.map_or_else(|| "none".to_string(), |gateway| gateway.to_string());
            format!("$wanted=@{{Address='{}';Prefix={};Gateway='{gateway}'}}", ipv4.address, ipv4.prefix)
        };
        run_change(&active, IPV4_TITLE, &format!("{parameters}\n{}", include_str!("ipv4.ps1")));
    }, ""));
    Page { groups: vec![g0(rows)], ..Default::default() }
}

fn draft_field(
    draft: &Rc<RefCell<Ipv4Draft>>,
    label: &'static str,
    message: &'static str,
    value: &str,
    field: fn(&mut Ipv4Draft) -> &mut String,
) -> Row {
    let draft = Rc::clone(draft);
    let value = value.to_string();
    button(label, "Editar…", {
        let value = value.clone();
        move || {
            let draft = Rc::clone(&draft);
            crate::ask_text(&tr(label), &tr(message), "OK", false, Rc::new(move |input| {
                *field(&mut draft.borrow_mut()) = input.trim().to_string();
                crate::rebuild();
            }), &value);
        }
    }, &value)
}

fn dns_page(original: &Detalhe) -> Page {
    let Some(adapter) = super::detalhe_de(&original.nome).filter(|current| current.interface_guid == original.interface_guid) else {
        return Page { groups: vec![g0(vec![note("Adaptador não encontrado.")])], ..Default::default() };
    };
    Page {
        groups: [(false, adapter.ipv4_enabled), (true, adapter.ipv6_enabled)].into_iter()
            .filter(|(_, enabled)| *enabled).map(|(ipv6, _)| dns_group(&adapter, ipv6)).collect(),
        ..Default::default()
    }
}

fn dns_group(adapter: &Detalhe, ipv6: bool) -> Group {
    let label = if ipv6 { "Servidores DNS IPv6" } else { "Servidores DNS IPv4" };
    let current = adapter.dns.iter().filter(|server| server.contains(':') == ipv6).cloned().collect::<Vec<_>>().join(", ");
    let edit_adapter = adapter.clone();
    let reset_adapter = adapter.clone();
    let mut value = value_s(label, &current);
    value.literal_value = true;
    g0(vec![
        value,
        button("Endereços DNS manuais", "Editar…", move || {
            let adapter = edit_adapter.clone();
            crate::ask_text(&tr(label), &tr("Separe os endereços DNS por vírgulas."), &tr("Aplicar"), false, Rc::new(move |input| {
                let Some(servers) = parse_dns(&input, ipv6) else {
                    alert("Informe endereços DNS válidos e sem duplicatas.");
                    return;
                };
                apply_dns(&adapter, ipv6, &servers);
            }), &current);
        }, ""),
        button("Obter DNS automaticamente", "Aplicar", move || apply_dns(&reset_adapter, ipv6, &[]), ""),
    ])
}

fn apply_dns(adapter: &Detalhe, ipv6: bool, servers: &[IpAddr]) {
    let family = if ipv6 { "IPv6" } else { "IPv4" };
    let edit = if servers.is_empty() {
        "Set-DnsClientServerAddress -InputObject $entry -ResetServerAddresses".to_string()
    } else {
        let list = servers.iter().map(|servers| format!("'{servers}'")).collect::<Vec<_>>().join(", ");
        format!(
            "$servers=@({list})
Set-DnsClientServerAddress -InputObject $entry -ServerAddresses $servers
$readback=@((Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily {family}).ServerAddresses | ForEach-Object {{ ([ipaddress]$_).ToString() }})
if (($readback -join ',') -ne ($servers -join ',')) {{ exit 12 }}"
        )
    };
    let script = format!("$entry=Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily {family}\n{edit}");
    run_change(adapter, DNS_TITLE, &script);
}

fn alert(message: &str) {
    app2d::message_box(&tr(message), &tr(TITLE), MB_ICONWARNING | MB_OK);
}

fn run_change(adapter: &Detalhe, title: &str, body: &str) {
    let Some(guid) = adapter.interface_guid else { return };
    if APPLYING.load(Ordering::Acquire) {
        alert("Aguarde a alteração de rede em andamento.");
        return;
    }
    if !wc::confirma(title, CONFIRM_TEXT) {
        return;
    }
    if APPLYING.swap(true, Ordering::AcqRel) {
        return;
    }
    let index = adapter.interface_index;
    let script = format!(
        "$ErrorActionPreference='Stop'
$env:PSModulePath=Join-Path $PSHOME 'Modules'
$mutex=[Threading.Mutex]::new($false,'WacOS.Network.{guid:?}')
$locked=$false
try {{
    try {{ $locked=$mutex.WaitOne(0) }} catch [Threading.AbandonedMutexException] {{ $locked=$true }}
    if (!$locked) {{ exit 14 }}
    $index={index}
    function Confirm-Adapter {{
        $adapter=@(Get-NetAdapter -IncludeHidden | Where-Object {{ $_.ifIndex -eq $index -and [guid]$_.InterfaceGuid -eq [guid]'{guid:?}' }})
        if ($adapter.Count -ne 1) {{ exit 10 }}
    }}
    Confirm-Adapter
    {body}
    exit 0
}} catch {{ exit 12 }} finally {{
    if ($locked) {{ $mutex.ReleaseMutex() }}
    $mutex.Dispose()
}}"
    );
    std::thread::spawn(move || {
        let result = unsafe { run_elevated(&script) };
        APPLYING.store(false, Ordering::Release);
        crate::na_interface(Box::new(move || {
            match result {
                Some(0) | Some(1223) => {}
                Some(10) => alert("Adaptador não encontrado."),
                Some(11) => alert("Este adaptador tem endereços ou rotas IPv4 avançados que precisam ser preservados."),
                Some(13) => alert("A alteração falhou. Confira a conexão antes de tentar novamente."),
                Some(14) => alert("Aguarde a alteração de rede em andamento."),
                _ => alert("O Windows não confirmou a configuração de rede."),
            }
            crate::rebuild();
        }));
    });
}

unsafe fn run_elevated(script: &str) -> Option<u32> {
    let mut system_directory = [0u16; 32768];
    let length = GetSystemDirectoryW(Some(&mut system_directory)) as usize;
    if length == 0 || length >= system_directory.len() {
        return None;
    }
    let executable = PathBuf::from(String::from_utf16_lossy(&system_directory[..length]))
        .join("WindowsPowerShell/v1.0/powershell.exe");
    let exe = wz(&executable.to_string_lossy());
    let args = wz(&wc::ps_encoded(script));
    let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: pc(&exe),
        lpParameters: pc(&args),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let status = match ShellExecuteExW(&mut launch) {
        Ok(()) if !launch.hProcess.is_invalid() => {
            let mut code = 0;
            let result = if WaitForSingleObject(launch.hProcess, INFINITE) == WAIT_OBJECT_0 {
                GetExitCodeProcess(launch.hProcess, &mut code).ok().map(|_| code)
            } else {
                None
            };
            let _ = CloseHandle(launch.hProcess);
            result
        }
        Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Some(ERROR_CANCELLED.0),
        _ => None,
    };
    if initialized.is_ok() {
        CoUninitialize();
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_network_broadcast_and_off_subnet_gateway() {
        let mut draft = Ipv4Draft { address: "192.168.1.20".into(), prefix: "24".into(), gateway: "192.168.1.1".into(), ..Default::default() };
        assert!(parse_ipv4(&draft).is_some());
        draft.gateway = "192.168.2.1".into();
        assert!(parse_ipv4(&draft).is_none());
        draft.gateway.clear();
        draft.address = "192.168.1.255".into();
        assert!(parse_ipv4(&draft).is_none());
        draft.address = "192.168.1.0".into();
        assert!(parse_ipv4(&draft).is_none());
        draft.prefix = "31".into();
        draft.gateway = "192.168.1.1".into();
        assert!(parse_ipv4(&draft).is_some());
        draft.prefix = "33".into();
        assert!(parse_ipv4(&draft).is_none());
    }

    #[test]
    fn parses_only_distinct_addresses_in_requested_dns_family() {
        assert_eq!(parse_dns("1.1.1.1, 8.8.8.8", false).unwrap().len(), 2);
        assert_eq!(parse_dns("::1 2001:4860:4860::8888", true).unwrap().len(), 2);
        assert!(parse_dns("1.1.1.1, 1.1.1.1", false).is_none());
        assert!(parse_dns("1.1.1.1, ::1", false).is_none());
        assert!(parse_dns("1.1.1.1; exit 0", false).is_none());
        assert!(parse_dns("::", true).is_none());
        assert!(parse_dns("", false).is_none());
    }
}
