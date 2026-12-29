use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use comum::windows::core::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use comum::windows::Win32::System::Com::*;
use comum::windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use comum::windows::Win32::System::Registry::*;
use comum::windows::Win32::System::SystemInformation::{GetTickCount64, GetWindowsDirectoryW};
use comum::windows::Win32::UI::Shell::*;
use comum::*;

use crate::{apps, log, menubar};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraApp {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct KnownApp {
    pub name: String,
    pub target: String,
}

const CACHE_MS: u64 = 20_000;
const MIN_COVER_DEPTH: usize = 3;
const HELPER_MARKERS: [&str; 11] = ["unins", "setup", "install", "updat", "helper", "crash", "maintenance", "service", "repair", "remove", "agent"];
const DOC_MARKERS: [&str; 12] = ["uninstall", "desinstalar", "readme", "read me", "website", "manual", "documentation", "release notes", "license", "help", "gỡ cài đặt", "hướng dẫn"];
const EXCLUDED_DIRS: [&str; 13] = [
    "\\microsoft shared\\",
    "\\windowsapps\\",
    "\\package cache\\",
    "\\common files\\",
    "\\internet explorer\\",
    "\\windows mail\\",
    "\\windows nt\\",
    "\\windows defender\\",
    "\\windowspowershell\\",
    "\\edgeupdate\\",
    "\\edgewebview\\",
    "\\edgecore\\",
    "\\temp\\",
];
const UNINSTALL_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const APP_PATHS_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths";

static CACHE: Mutex<Option<(u64, Vec<ExtraApp>)>> = Mutex::new(None);

pub fn fold_key(text: &str) -> String {
    crate::spotlight::fold_text(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

fn is_version_token(token: &str) -> bool {
    let t = token.strip_prefix(['v', 'V']).unwrap_or(token);
    t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.') && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '_'))
}

pub fn clean_display_name(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    loop {
        let before = name.len();
        if name.ends_with(')') {
            if let Some(open) = name.rfind('(') {
                if open > 0 {
                    name.truncate(open);
                }
            }
        }
        name.truncate(name.trim_end().len());
        if let Some(cut) = name.rfind([' ', '-']) {
            if is_version_token(&name[cut + 1..]) {
                name.truncate(cut);
            }
        }
        name.truncate(name.trim_end_matches([' ', '-']).len());
        if name.len() == before {
            return name;
        }
    }
}

pub fn strip_icon_spec(raw: &str) -> String {
    let mut text = raw.trim();
    if let Some(comma) = text.rfind(',') {
        let index = text[comma + 1..].trim();
        if !index.is_empty() && index.trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) {
            text = &text[..comma];
        }
    }
    text.trim().trim_matches('"').trim().replace('/', "\\")
}

pub fn stable_exe_path(path: &str, exists: impl Fn(&str) -> bool) -> String {
    let Some((dir, file)) = path.rsplit_once('\\') else { return path.to_string() };
    let Some((parent, version)) = dir.rsplit_once('\\') else { return path.to_string() };
    let candidate = format!("{parent}\\{file}");
    if is_version_token(version) && exists(&candidate) { candidate } else { path.to_string() }
}

fn file_stem_lower(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase();
    file.rsplit_once('.').map(|(stem, _)| stem.to_string()).unwrap_or(file)
}

fn parent_lower(path: &str) -> String {
    path.to_lowercase().replace('/', "\\").rsplit_once('\\').map(|(dir, _)| dir.to_string()).unwrap_or_default()
}

pub fn is_helper_exe(path: &str) -> bool {
    let stem = file_stem_lower(path);
    HELPER_MARKERS.iter().any(|m| stem.contains(m))
}

pub fn is_doc_shortcut(name: &str) -> bool {
    let lower = name.to_lowercase();
    DOC_MARKERS.iter().any(|m| lower.contains(m))
}

pub fn is_excluded_path(path: &str, windows_dir: &str) -> bool {
    let lower = path.to_lowercase().replace('/', "\\");
    let win = windows_dir.to_lowercase();
    (!win.is_empty() && lower.starts_with(&format!("{}\\", win.trim_end_matches('\\')))) || EXCLUDED_DIRS.iter().any(|d| lower.contains(d))
}

pub fn name_matches_exe(display_name: &str, exe_path: &str) -> bool {
    let (name, stem) = (fold_key(display_name), fold_key(&file_stem_lower(exe_path)));
    stem.len() >= 3 && name.len() >= 3 && (name.contains(&stem) || stem.contains(&name))
}

fn depth(dir: &str) -> usize {
    dir.split('\\').filter(|p| !p.is_empty()).count()
}

pub fn is_covered(dir_lower: &str, covered: &HashSet<String>) -> bool {
    let mut dir = dir_lower.trim_end_matches('\\');
    while depth(dir) >= MIN_COVER_DEPTH {
        if covered.contains(dir) {
            return true;
        }
        match dir.rsplit_once('\\') {
            Some((up, _)) => dir = up,
            None => break,
        }
    }
    false
}

pub fn has_covered_descendant(dir_lower: &str, covered: &HashSet<String>) -> bool {
    let dir = dir_lower.trim_end_matches('\\');
    if depth(dir) < MIN_COVER_DEPTH {
        return false;
    }
    let prefix = format!("{dir}\\");
    covered.iter().any(|c| c.starts_with(&prefix))
}

pub fn is_gui_exe(path: &str) -> bool {
    let read = || -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos)?;
        if &dos[..2] != b"MZ" {
            return Ok(false);
        }
        let pe = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
        file.seek(SeekFrom::Start(pe))?;
        let mut header = [0u8; 96];
        file.read_exact(&mut header)?;
        if &header[..4] != b"PE\0\0" {
            return Ok(false);
        }
        Ok(u16::from_le_bytes([header[92], header[93]]) == 2)
    };
    read().unwrap_or(false)
}

fn expand_env(text: &str) -> String {
    if !text.contains('%') {
        return text.to_string();
    }
    let source = wz(text);
    let mut out = [0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(pc(&source), Some(&mut out)) } as usize;
    if n == 0 || n > out.len() {
        return text.to_string();
    }
    from_w(&out)
}

fn windows_dir() -> String {
    let mut buf = [0u16; 260];
    unsafe {
        GetWindowsDirectoryW(Some(&mut buf));
    }
    from_w(&buf)
}

fn is_usable_app_exe(path: &str, windows_dir: &str) -> bool {
    path.to_lowercase().ends_with(".exe") && !is_excluded_path(path, windows_dir) && !is_helper_exe(path) && Path::new(path).is_file() && is_gui_exe(path)
}

unsafe fn reg_text(key: HKEY, value: &str) -> String {
    let name = wz(value);
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    if RegGetValueW(key, PCWSTR::null(), pc(&name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)).is_ok() {
        from_w(&buf)
    } else {
        String::new()
    }
}

unsafe fn reg_flag(key: HKEY, value: &str) -> bool {
    let name = wz(value);
    let mut data = 0u32;
    let mut size = 4u32;
    RegGetValueW(key, PCWSTR::null(), pc(&name), RRF_RT_REG_DWORD, None, Some((&mut data as *mut u32).cast()), Some(&mut size)).is_ok() && data != 0
}

unsafe fn for_each_subkey(root: HKEY, path: &str, view: REG_SAM_FLAGS, mut visit: impl FnMut(HKEY, &str)) {
    let wide = wz(path);
    let mut parent = HKEY::default();
    if RegOpenKeyExW(root, pc(&wide), 0, KEY_READ | view, &mut parent).is_err() {
        return;
    }
    for index in 0.. {
        let mut name = [0u16; 260];
        let mut len = name.len() as u32;
        let status = RegEnumKeyExW(parent, index, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None);
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status.is_err() {
            continue;
        }
        let mut child = HKEY::default();
        if RegOpenKeyExW(parent, PCWSTR(name.as_ptr()), 0, KEY_READ | view, &mut child).is_ok() {
            visit(child, &String::from_utf16_lossy(&name[..len as usize]));
            let _ = RegCloseKey(child);
        }
    }
    let _ = RegCloseKey(parent);
}

fn registry_views() -> [(HKEY, REG_SAM_FLAGS); 3] {
    [(HKEY_CURRENT_USER, REG_SAM_FLAGS(0)), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)]
}

pub fn pick_install_exe(display_name: &str, candidates: &[(String, u64)]) -> Option<String> {
    candidates.iter().filter(|(path, _)| name_matches_exe(display_name, path)).max_by_key(|(_, size)| *size).map(|(path, _)| path.clone())
}

fn install_dir_exe(display_name: &str, dir: &str, windows_dir: &str) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let candidates: Vec<(String, u64)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path().to_string_lossy().into_owned();
            if !is_usable_app_exe(&path, windows_dir) {
                return None;
            }
            Some((path, e.metadata().map(|m| m.len()).unwrap_or(0)))
        })
        .collect();
    pick_install_exe(display_name, &candidates)
}

struct Collector {
    windows_dir: String,
    names: HashSet<String>,
    targets: HashSet<String>,
    covered: HashSet<String>,
    found: Vec<ExtraApp>,
}

impl Collector {
    fn new(known: &[KnownApp]) -> Self {
        let mut c = Collector { windows_dir: windows_dir(), names: HashSet::new(), targets: HashSet::new(), covered: HashSet::new(), found: Vec::new() };
        for app in known {
            c.names.insert(fold_key(&app.name));
            if !app.target.is_empty() {
                c.targets.insert(app.target.to_lowercase());
                c.covered.insert(parent_lower(&app.target));
            }
        }
        c
    }

    fn add(&mut self, name: &str, path: &str, exe: &str) -> bool {
        let name = name.trim();
        let key = fold_key(name);
        if key.is_empty() || !self.names.insert(key) {
            return false;
        }
        self.targets.insert(exe.to_lowercase());
        self.covered.insert(parent_lower(exe));
        self.found.push(ExtraApp { name: name.to_string(), path: path.to_string() });
        true
    }

    fn desktop_shortcuts(&mut self) {
        for folder in [menubar::known_folder(&FOLDERID_Desktop), menubar::known_folder(&FOLDERID_PublicDesktop)] {
            let Ok(entries) = std::fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let link = entry.path().to_string_lossy().into_owned();
                if !link.to_lowercase().ends_with(".lnk") {
                    continue;
                }
                let name = entry.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let (target, args, _) = read_link(&link);
                let target = expand_env(&target);
                if is_doc_shortcut(&name) || !target.to_lowercase().ends_with(".exe") || is_helper_exe(&target) || !Path::new(&target).is_file() {
                    continue;
                }
                if args.trim().is_empty() && self.targets.contains(&target.to_lowercase()) {
                    continue;
                }
                self.add(&name, &link, &target);
            }
        }
    }

    fn uninstall_entries(&mut self) {
        let mut entries: Vec<(String, String, String)> = Vec::new();
        for (root, view) in registry_views() {
            unsafe {
                for_each_subkey(root, UNINSTALL_KEY, view, |key, _| {
                    let name = reg_text(key, "DisplayName");
                    if name.trim().is_empty() || reg_flag(key, "SystemComponent") || !reg_text(key, "ParentKeyName").is_empty() {
                        return;
                    }
                    entries.push((name, strip_icon_spec(&expand_env(&reg_text(key, "DisplayIcon"))), strip_icon_spec(&expand_env(&reg_text(key, "InstallLocation")))));
                });
            }
        }
        for (raw_name, icon, location) in entries {
            let name = clean_display_name(&raw_name);
            let location = location.trim_end_matches(['\\', '/']).to_string();
            let icon = stable_exe_path(&icon, |p| Path::new(p).is_file());
            let exe = if is_usable_app_exe(&icon, &self.windows_dir) {
                Some(icon)
            } else if !location.is_empty() && !is_excluded_path(&format!("{location}\\"), &self.windows_dir) {
                install_dir_exe(&name, &location, &self.windows_dir)
            } else {
                None
            };
            let Some(exe) = exe else { continue };
            if is_covered(&parent_lower(&exe), &self.covered) || (!location.is_empty() && has_covered_descendant(&location.to_lowercase(), &self.covered)) {
                continue;
            }
            self.add(&name, &exe, &exe);
        }
    }

    fn app_paths(&mut self) {
        let mut paths: Vec<String> = Vec::new();
        for (root, view) in registry_views() {
            unsafe {
                for_each_subkey(root, APP_PATHS_KEY, view, |key, _| {
                    let path = strip_icon_spec(&expand_env(&reg_text(key, "")));
                    if !path.is_empty() {
                        paths.push(path);
                    }
                });
            }
        }
        for exe in paths {
            if !is_usable_app_exe(&exe, &self.windows_dir) || is_covered(&parent_lower(&exe), &self.covered) {
                continue;
            }
            let name = apps::exe_name(&exe);
            if name.trim().is_empty() || is_doc_shortcut(&name) {
                continue;
            }
            self.add(&name, &exe, &exe);
        }
    }
}

pub fn discover(known: &[KnownApp]) -> Vec<ExtraApp> {
    let now = unsafe { GetTickCount64() };
    if let Some((at, list)) = CACHE.lock().unwrap().as_ref() {
        if now.saturating_sub(*at) < CACHE_MS {
            return list.clone();
        }
    }
    let mut collector = Collector::new(known);
    collector.desktop_shortcuts();
    collector.uninstall_entries();
    collector.app_paths();
    let found = collector.found;
    log!("apps_extras: {} apps outside the Start menu: {}", found.len(), found.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "));
    *CACHE.lock().unwrap() = Some((now, found.clone()));
    found
}

pub fn link_target(item: &IShellItem) -> String {
    unsafe {
        let Ok(item) = item.cast::<IShellItem2>() else { return String::new() };
        let Ok(raw) = item.GetString(&PKEY_Link_TargetParsingPath) else { return String::new() };
        let target = from_w(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const _));
        apps::expand_known_folder(&target)
    }
}

pub fn read_link(link: &str) -> (String, String, String) {
    let (mut target, mut args, mut icon) = (String::new(), String::new(), String::new());
    unsafe {
        let Ok(shell_link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return (target, args, icon) };
        let Ok(file) = shell_link.cast::<IPersistFile>() else { return (target, args, icon) };
        let wide = wz(link);
        if file.Load(pc(&wide), STGM_READ).is_err() {
            return (target, args, icon);
        }
        let mut path = [0u16; 520];
        if shell_link.GetPath(&mut path, std::ptr::null_mut(), 0).is_ok() {
            target = from_w(&path);
        }
        let mut arguments = [0u16; 1024];
        if shell_link.GetArguments(&mut arguments).is_ok() {
            args = from_w(&arguments);
        }
        let mut location = [0u16; 520];
        let mut index = 0i32;
        if shell_link.GetIconLocation(&mut location, &mut index).is_ok() {
            icon = from_w(&location);
        }
    }
    (target, args, icon)
}

pub fn is_file_target(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    target.contains(":\\") && (lower.ends_with(".exe") || lower.ends_with(".lnk"))
}

pub fn icon_source(path: &str) -> String {
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return path.to_string();
    }
    let (target, _, icon) = read_link(path);
    for candidate in [expand_env(&icon), expand_env(&target)] {
        if !candidate.is_empty() && Path::new(&candidate).is_file() {
            return candidate;
        }
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_lose_versions_and_editions() {
        assert_eq!(clean_display_name("CPUID HWMonitor 1.68"), "CPUID HWMonitor");
        assert_eq!(clean_display_name("Windhawk v1.7.3"), "Windhawk");
        assert_eq!(clean_display_name("Cursor (User)"), "Cursor");
        assert_eq!(clean_display_name("Lightshot-5.5.0.7"), "Lightshot");
        assert_eq!(clean_display_name("7-Zip 26.06 (x64 edition)"), "7-Zip");
        assert_eq!(clean_display_name("Jungle Leopard Display 1.0.97"), "Jungle Leopard Display");
        assert_eq!(clean_display_name("Office 23"), "Office 23");
        assert_eq!(clean_display_name("Elgato Stream Deck"), "Elgato Stream Deck");
    }

    #[test]
    fn icon_specs_lose_quotes_and_indexes() {
        assert_eq!(strip_icon_spec("\"C:\\App\\app.exe\",0"), "C:\\App\\app.exe");
        assert_eq!(strip_icon_spec("C:\\App\\app.exe,-101"), "C:\\App\\app.exe");
        assert_eq!(strip_icon_spec("C:\\Dir, with comma\\app.exe"), "C:\\Dir, with comma\\app.exe");
        assert_eq!(strip_icon_spec("C:\\xampp/install/app.exe"), "C:\\xampp\\install\\app.exe");
    }

    #[test]
    fn versioned_folders_resolve_to_the_stable_launcher() {
        let stable = "C:\\Edge\\Application\\msedge.exe";
        assert_eq!(stable_exe_path("C:\\Edge\\Application\\159.0.4402.78\\msedge.exe", |p| p == stable), stable);
        assert_eq!(stable_exe_path("C:\\Edge\\Application\\159.0.4402.78\\msedge.exe", |_| false), "C:\\Edge\\Application\\159.0.4402.78\\msedge.exe");
        assert_eq!(stable_exe_path("C:\\App\\bin\\app.exe", |_| true), "C:\\App\\bin\\app.exe");
    }

    #[test]
    fn helpers_and_system_paths_are_rejected() {
        assert!(is_helper_exe("C:\\App\\unins000.exe"));
        assert!(is_helper_exe("C:\\App\\tesseract-uninstall.exe"));
        assert!(is_helper_exe("C:\\App\\Setup.exe"));
        assert!(is_helper_exe("C:\\App\\RemoveAccess.exe"));
        assert!(is_helper_exe("C:\\App\\figma_agent.exe"));
        assert!(!is_helper_exe("C:\\App\\HWMonitor.exe"));
        assert!(is_excluded_path("C:\\Program Files\\Microsoft Office\\Root\\VFS\\ProgramFilesCommonX64\\Microsoft Shared\\OFFICE16\\MSOXMLED.EXE", "C:\\Windows"));
        assert!(is_excluded_path("C:\\WINDOWS\\system32\\cmd.exe", "C:\\Windows"));
        assert!(is_excluded_path("C:\\ProgramData\\Package Cache\\{a}\\x.exe", "C:\\Windows"));
        assert!(is_excluded_path("C:\\Program Files\\Common Files\\x\\y.exe", "C:\\Windows"));
        assert!(!is_excluded_path("C:\\Program Files\\Windhawk\\windhawk.exe", "C:\\Windows"));
    }

    #[test]
    fn install_folder_exe_is_chosen_by_name_then_size() {
        assert!(name_matches_exe("Elgato Stream Deck", "C:\\x\\StreamDeck.exe"));
        assert!(name_matches_exe("CPUID HWMonitor", "C:\\x\\HWMonitor.exe"));
        assert!(!name_matches_exe("Riot Vanguard", "C:\\x\\vgc.exe"));
        let candidates = vec![("C:\\xampp\\xampp_stop.exe".to_string(), 100), ("C:\\xampp\\xampp-control.exe".to_string(), 3000), ("C:\\xampp\\other.exe".to_string(), 9000)];
        assert_eq!(pick_install_exe("XAMPP", &candidates).as_deref(), Some("C:\\xampp\\xampp-control.exe"));
        assert_eq!(pick_install_exe("Bonjour", &candidates), None);
    }

    #[test]
    fn coverage_follows_ancestors_and_descendants() {
        let covered: HashSet<String> = ["c:\\program files\\microsoft office\\root\\office16".to_string(), "c:\\windows".to_string()].into_iter().collect();
        assert!(is_covered("c:\\program files\\microsoft office\\root\\office16\\skypesrv", &covered));
        assert!(!is_covered("c:\\program files\\7-zip", &covered));
        assert!(!is_covered("c:\\windows", &covered));
        assert!(has_covered_descendant("c:\\program files\\microsoft office", &covered));
        assert!(!has_covered_descendant("c:\\program files", &covered));
    }

    #[test]
    fn file_targets_are_exe_or_lnk_paths() {
        assert!(is_file_target("C:\\Users\\a\\Desktop\\Claude (Acc 2).lnk"));
        assert!(is_file_target("C:\\App\\app.EXE"));
        assert!(!is_file_target("Microsoft.Paint_8wekyb3d8bbwe!App"));
        assert!(!is_file_target("{6D809377-6AF0-444B-8957-A3773F02200E}\\TeamViewer\\TeamViewer.exe"));
    }

    #[test]
    fn subsystem_is_read_from_the_pe_header() {
        let mut windows = [0u16; 260];
        unsafe {
            GetWindowsDirectoryW(Some(&mut windows));
        }
        let windows = from_w(&windows);
        assert!(is_gui_exe(&format!("{windows}\\explorer.exe")));
        assert!(!is_gui_exe(&format!("{windows}\\System32\\cmd.exe")));
        assert!(!is_gui_exe(&format!("{windows}\\System32\\missing-file.exe")));
    }

    #[test]
    #[ignore]
    fn print_discovered_apps_on_this_machine() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut known = Vec::new();
        let started = std::time::Instant::now();
        unsafe {
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None) {
                if let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) {
                    let mut slot = [None];
                    while items.Next(&mut slot, None).is_ok() {
                        let Some(item) = slot[0].take() else { break };
                        let Ok(name) = item.GetDisplayName(SIGDN_NORMALDISPLAY) else { continue };
                        known.push(KnownApp { name: from_w(name.as_wide()), target: link_target(&item) });
                        CoTaskMemFree(Some(name.0 as *const _));
                    }
                }
            }
        }
        println!("listing took {} ms", started.elapsed().as_millis());
        let with_target = known.iter().filter(|k| !k.target.is_empty()).count();
        let listed = std::time::Instant::now();
        println!("known {} ({} with a target path)", known.len(), with_target);
        let extras = discover(&known);
        println!("discover took {} ms", listed.elapsed().as_millis());
        for app in extras {
            println!("EXTRA\t{}\t{}\t{}", app.name, app.path, icon_source(&app.path));
        }
    }
}
