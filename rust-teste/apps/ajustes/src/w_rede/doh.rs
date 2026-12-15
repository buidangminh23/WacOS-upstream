use std::net::IpAddr;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use comum::windows::core::*;
use comum::windows::Win32::Foundation::{FreeLibrary, WIN32_ERROR};
use comum::windows::Win32::NetworkManagement::IpHelper::*;
use comum::windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use crate::modelo::{Page, Row};
use crate::paginas::*;
use crate::w_comum as wc;

use super::Detalhe;

const TITLE: &str = "DNS criptografado";
type ReadSettings = unsafe extern "system" fn(GUID, *mut DNS_INTERFACE_SETTINGS) -> WIN32_ERROR;
type FreeSettings = unsafe extern "system" fn(*mut DNS_INTERFACE_SETTINGS);

struct Server {
    address: String,
    mode: &'static str,
    udp_fallback: bool,
}

struct Family {
    label: &'static str,
    adapter: Option<Vec<Server>>,
    profile: Option<Vec<Server>>,
}

pub(super) fn row(adapter: &Detalhe) -> Option<Row> {
    let guid = adapter.interface_guid.filter(|_| adapter.supported_ip_adapter)?;
    let families = [(false, adapter.ipv4_enabled), (true, adapter.ipv6_enabled)];
    let windows_uri = if adapter.wifi { "ms-settings:network-wifi" } else { "ms-settings:network-ethernet" };
    Some(link(TITLE, move || {
        let snapshot = Arc::new(Mutex::new(None));
        if !crate::modo_foto() {
            let finished = Arc::clone(&snapshot);
            std::thread::spawn(move || {
                let data = unsafe { read_adapter(guid, families) };
                *finished.lock().unwrap() = Some(data);
                crate::na_interface(Box::new(crate::rebuild));
            });
        }
        crate::push(TITLE, Rc::new(move || page(&snapshot, windows_uri)));
    }, 0xE774, C_BLUE))
}

fn page(snapshot: &Mutex<Option<Vec<Family>>>, windows_uri: &'static str) -> Page {
    let lookup = snapshot.lock().unwrap();
    let mut page = Page::default();
    if let Some(families) = lookup.as_ref() {
        for family in families {
            page.groups.push(g(family_rows(family), family.label, ""));
        }
    } else {
        page.groups.push(g0(vec![note("Consultando o Windows…")]));
    }
    page.groups.push(g0(vec![wc::so_windows("Editar DNS criptografado", windows_uri, "")]));
    page
}

fn family_rows(family: &Family) -> Vec<Row> {
    let mut rows = Vec::new();
    if let (Some(adapter), Some(profile)) = (&family.adapter, &family.profile) {
        for (label, servers) in [("DNS do adaptador", adapter), ("DNS do perfil de rede", profile)] {
            for server in servers {
                let mut row = value_s(label, &format!("{} · {}", server.address, comum::tr(server.mode)));
                row.literal_value = true;
                if server.udp_fallback {
                    row.detail = "Permite DNS sem criptografia se o DoH falhar.".into();
                }
                rows.push(row);
            }
        }
        if rows.is_empty() {
            rows.push(note("Nenhuma configuração de DNS específica para esta família."));
        }
    } else {
        rows.push(note("Estado do DNS criptografado indisponível."));
    }
    rows
}

unsafe fn read_adapter(guid: GUID, families: [(bool, bool); 2]) -> Vec<Family> {
    let mut results: Vec<_> = families.into_iter().filter(|(_, supported)| *supported).map(|(ipv6, _)| {
        (ipv6, Family { label: if ipv6 { "IPv6" } else { "IPv4" }, adapter: None, profile: None })
    }).collect();
    if let Ok(library) = LoadLibraryExW(w!("iphlpapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
        if let (Some(read), Some(free)) = (
            GetProcAddress(library, s!("GetInterfaceDnsSettings")),
            GetProcAddress(library, s!("FreeInterfaceDnsSettings")),
        ) {
            let read: ReadSettings = std::mem::transmute(read);
            let free: FreeSettings = std::mem::transmute(free);
            for (ipv6, family) in &mut results {
                let flags = if *ipv6 { u64::from(DNS_SETTING_IPV6) } else { 0 };
                let mut config = DNS_INTERFACE_SETTINGS3 { Version: DNS_INTERFACE_SETTINGS_VERSION3, Flags: flags, ..Default::default() };
                let pointer = (&mut config as *mut DNS_INTERFACE_SETTINGS3).cast::<DNS_INTERFACE_SETTINGS>();
                if read(guid, pointer).0 == 0 {
                    if config.Flags & u64::from(DNS_SETTING_IPV6) == flags {
                        family.adapter = read_servers(*ipv6, config.NameServer, config.ServerProperties, config.cServerProperties);
                        family.profile = read_servers(*ipv6, config.ProfileNameServer, config.ProfileServerProperties, config.cProfileServerProperties);
                    }
                    free(pointer);
                }
            }
        }
        let _ = FreeLibrary(library);
    }
    results.into_iter().map(|(_, result)| result).collect()
}

unsafe fn read_servers(ipv6: bool, addresses: PWSTR, properties: *const DNS_SERVER_PROPERTY, count: u32) -> Option<Vec<Server>> {
    let list = if addresses.is_null() { String::new() } else { addresses.to_string().ok()? };
    let mut servers = list.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|s| !s.is_empty()).map(|address| {
        let ip: IpAddr = address.split('%').next()?.parse().ok()?;
        if ip.is_ipv6() != ipv6 {
            return None;
        }
        Some(Server { address: address.to_string(), mode: "Sem configuração explícita de DoH", udp_fallback: false })
    }).collect::<Option<Vec<_>>>()?;
    if count == 0 {
        return Some(servers);
    }
    if properties.is_null() || count as usize > servers.len() {
        return None;
    }
    for property in std::slice::from_raw_parts(properties, count as usize) {
        if property.Version != DNS_SERVER_PROPERTY_VERSION1 || property.Type != DnsServerDohProperty {
            return None;
        }
        let server = servers.get_mut(property.ServerIndex as usize)?;
        let doh = property.Property.DohSettings.as_ref()?;
        server.mode = match (doh.Flags & u64::from(DNS_DOH_SERVER_SETTINGS_ENABLE_AUTO) != 0,
            doh.Flags & u64::from(DNS_DOH_SERVER_SETTINGS_ENABLE) != 0) {
            (true, false) => "DoH com modelo do Windows",
            (false, true) => "DoH com modelo personalizado",
            (false, false) => "Sem configuração explícita de DoH",
            _ => return None,
        };
        server.udp_fallback = doh.Flags & u64::from(DNS_DOH_SERVER_SETTINGS_FALLBACK_TO_UDP) != 0;
    }
    Some(servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_doh_to_its_server_index_and_checks_ip_family() {
        let mut list = comum::wz("192.0.2.1, 192.0.2.2");
        let names = PWSTR(list.as_mut_ptr());
        let mut settings = DNS_DOH_SERVER_SETTINGS {
            Flags: u64::from(DNS_DOH_SERVER_SETTINGS_ENABLE_AUTO | DNS_DOH_SERVER_SETTINGS_FALLBACK_TO_UDP),
            ..Default::default()
        };
        let property = DNS_SERVER_PROPERTY {
            Version: DNS_SERVER_PROPERTY_VERSION1,
            ServerIndex: 1,
            Type: DnsServerDohProperty,
            Property: DNS_SERVER_PROPERTY_TYPES { DohSettings: &mut settings },
        };
        let servers = unsafe { read_servers(false, names, &property, 1) }.unwrap();
        assert_eq!(servers[0].mode, "Sem configuração explícita de DoH");
        assert_eq!(servers[1].mode, "DoH com modelo do Windows");
        assert!(servers[1].udp_fallback);
        assert!(unsafe { read_servers(true, names, &property, 1) }.is_none());
        let invalid = DNS_SERVER_PROPERTY { ServerIndex: 2, ..property };
        assert!(unsafe { read_servers(false, names, &invalid, 1) }.is_none());
    }
}
