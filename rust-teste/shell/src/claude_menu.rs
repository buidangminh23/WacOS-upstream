use comum::ctxmenu::Item;
use comum::windows::core::{w, Interface, VARIANT};
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::System::Com::*;
use comum::windows::Win32::System::SystemInformation::GetTickCount;
use comum::windows::Win32::UI::Accessibility::*;
use comum::windows::Win32::UI::WindowsAndMessaging::*;
use std::time::{Duration, Instant};

const BASE: i32 = 0x2000_0000;
type Path = Vec<String>;

#[derive(Clone, Default)]
pub struct Menu {
    pub items: Vec<Item>,
    pub titles: Vec<String>,
    pub complete: bool,
    paths: Vec<Path>,
}

impl Menu {
    pub fn select_group(&mut self, title: &str) -> bool {
        let Some(group) = self.items.iter().find(|item| item.label == title && !item.sub.is_empty()) else {
            return false;
        };
        self.items = group.sub.clone();
        true
    }

    pub fn action(&self, id: i32) -> Option<Path> {
        self.paths.get(id.checked_sub(BASE)? as usize).cloned()
    }

    fn leaf(&mut self, path: Path, enabled: bool, checked: bool) -> Item {
        let (label, shortcut) = split_label(path.last().unwrap());
        let item = Item::new(label, BASE + self.paths.len() as i32)
            .shortcut(shortcut)
            .disabled(!enabled)
            .checked(checked);
        self.paths.push(path);
        item
    }
}

fn split_label(name: &str) -> (&str, &str) {
    for (i, _) in name.match_indices(' ') {
        let suffix = &name[i + 1..];
        if ["Ctrl+", "Alt+", "Shift+", "Win+"].iter().any(|s| suffix.starts_with(s))
            || suffix
                .strip_prefix('F')
                .and_then(|n| n.parse::<u8>().ok())
                .is_some_and(|n| (1..=24).contains(&n))
        {
            return (&name[..i], suffix);
        }
    }
    (name, "")
}

pub fn target(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    (pid != 0
        && crate::shell::class_name(hwnd) == "Chrome_WidgetWin_1"
        && crate::apps::exe_of_pid(pid)
            .rsplit(['/', '\\'])
            .next()?
            .eq_ignore_ascii_case("claude.exe"))
    .then_some(pid)
}

struct Session {
    app: HWND,
    pid: u32,
    uia: IUIAutomation,
    deadline: Instant,
    opened: bool,
    truncated: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.opened && target(self.app) == Some(self.pid) {
            unsafe {
                let _ = PostMessageW(self.app, WM_CANCELMODE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    let (owner, windows) = &mut *(param.0 as *mut (HWND, Vec<HWND>));
    if IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).ok() == Some(*owner) && crate::shell::class_name(hwnd) == "Chrome_WidgetWin_1" {
        windows.push(hwnd);
    }
    TRUE
}

type Element = IUIAutomationElement;

const EXPAND: comum::windows::core::PCWSTR = w!("WacOSClaudeExpand");

struct Expansion(HWND, HANDLE);

impl Expansion {
    unsafe fn begin(app: HWND) -> Option<Self> {
        let stamp = HANDLE(GetTickCount().max(1) as usize as *mut _);
        SetPropW(app, EXPAND, stamp).ok()?;
        Some(Self(app, stamp))
    }
}

impl Drop for Expansion {
    fn drop(&mut self) {
        unsafe {
            if GetPropW(self.0, EXPAND) == self.1 {
                let _ = RemovePropW(self.0, EXPAND);
            }
        }
    }
}

impl Session {
    unsafe fn active(&self) -> bool {
        Instant::now() < self.deadline && GetForegroundWindow() == self.app
    }

    unsafe fn popup(&self, name: &str) -> Option<Element> {
        let mut owned = (self.app, Vec::<HWND>::new());
        let thread = GetWindowThreadProcessId(self.app, None);
        let _ = EnumThreadWindows(thread, Some(collect), LPARAM(&mut owned as *mut _ as isize));
        let cond = self
            .uia
            .CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from("SubmenuView"))
            .ok()?;
        owned.1.into_iter().find_map(|h| {
            let e = self.uia.ElementFromHandle(h).ok()?.FindFirst(TreeScope_Descendants, &cond).ok()?;
            (e.CurrentControlType().ok()? == UIA_MenuControlTypeId && e.CurrentName().ok()?.to_string() == name).then_some(e)
        })
    }

    unsafe fn expand(&mut self, e: &Element, name: &str) -> Option<Element> {
        if !self.active() || !e.CurrentIsEnabled().ok()?.as_bool() {
            return None;
        }
        let pattern = e
            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
            .ok()?;
        let _scope = Expansion::begin(self.app)?;
        self.opened = true;
        pattern.Expand().ok()?;
        let start = Instant::now();
        while self.active() && start.elapsed() < Duration::from_millis(500) {
            if let Some(menu) = self.popup(name) {
                return Some(menu);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        None
    }

    unsafe fn children(&self, menu: &Element) -> Option<Vec<Element>> {
        let cache = self.uia.CreateCacheRequest().ok()?;
        for p in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_ToggleToggleStatePropertyId,
        ] {
            cache.AddProperty(p).ok()?;
        }
        let all = self.uia.CreateTrueCondition().ok()?;
        let nodes = menu.FindAllBuildCache(TreeScope_Children, &all, &cache).ok()?;
        (0..nodes.Length().ok()?).map(|i| nodes.GetElement(i).ok()).collect()
    }

    unsafe fn read(&mut self, parent: &Element, path: &[String], result: &mut Menu) -> Option<Vec<Item>> {
        if path.len() > 6 || !self.active() {
            return None;
        }
        let mut items = Vec::new();
        for child in self.children(parent)? {
            if child.CachedControlType().ok()? == UIA_SeparatorControlTypeId {
                items.push(Item::sep());
                continue;
            }
            let name = child.CachedName().ok()?.to_string();
            if name.is_empty() {
                continue;
            }
            let enabled = child.CachedIsEnabled().ok()?.as_bool();
            let mut next = path.to_vec();
            next.push(name.clone());
            let nested = child
                .GetCachedPropertyValue(UIA_IsExpandCollapsePatternAvailablePropertyId)
                .ok()
                .and_then(|v| bool::try_from(&v).ok())
                .unwrap_or(false);
            if nested {
                let entries = if enabled {
                    let read = self.expand(&child, &name).and_then(|sub| self.read(&sub, &next, result));
                    self.truncated |= read.is_none();
                    read.unwrap_or_default()
                } else {
                    Vec::new()
                };
                items.push(Item::new(name, 0).disabled(entries.is_empty()).sub(entries));
            } else {
                let checked = child
                    .GetCachedPropertyValue(UIA_ToggleToggleStatePropertyId)
                    .ok()
                    .and_then(|v| i32::try_from(&v).ok())
                    == Some(ToggleState_On.0);
                items.push(result.leaf(next, enabled, checked));
            }
        }
        Some(items)
    }

    unsafe fn perform(&mut self, mut menu: Element, path: &[String]) -> Option<()> {
        for (i, name) in path.iter().enumerate() {
            let mut entries = self
                .children(&menu)?
                .into_iter()
                .filter(|e| e.CachedName().is_ok_and(|n| n.to_string() == *name));
            let entry = entries.next()?;
            if entries.next().is_some() || !entry.CurrentIsEnabled().ok()?.as_bool() || !self.active() {
                return None;
            }
            if i + 1 < path.len() {
                menu = self.expand(&entry, name)?;
            } else {
                if target(self.app) != Some(self.pid) {
                    return None;
                }
                if let Ok(inv) = entry.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    inv.Invoke().ok()?;
                } else {
                    entry
                        .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .ok()?
                        .Toggle()
                        .ok()?;
                }
                self.opened = false;
                return Some(());
            }
        }
        None
    }
}

fn with_menu<T>(handle: isize, pid: u32, work: impl FnOnce(&mut Session, Element) -> Option<T>) -> Option<T> {
    unsafe {
        let app = HWND(handle as *mut _);
        let start = Instant::now();
        while GetForegroundWindow() != app && start.elapsed() < Duration::from_millis(150) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if GetForegroundWindow() != app || target(app) != Some(pid) {
            return None;
        }
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let result = (|| {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            if let Ok(options) = uia.cast::<IUIAutomation2>() {
                let _ = options.SetConnectionTimeout(600);
                let _ = options.SetTransactionTimeout(900);
            }
            let mut s = Session {
                app,
                pid,
                uia,
                deadline: Instant::now() + Duration::from_secs(3),
                opened: false,
                truncated: false,
            };
            if s.popup("").is_some() {
                return None;
            }
            let name = s.uia.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("Menu")).ok()?;
            let button = s
                .uia
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))
                .ok()?;
            let cond = s.uia.CreateAndCondition(&name, &button).ok()?;
            let opener = s.uia.ElementFromHandle(app).ok()?.FindFirst(TreeScope_Descendants, &cond).ok()?;
            let root = s.expand(&opener, "")?;
            work(&mut s, root)
        })();
        CoUninitialize();
        result
    }
}

pub fn snapshot(handle: isize, pid: u32, title: Option<&str>) -> Option<Menu> {
    with_menu(handle, pid, |s, root| unsafe {
        let mut menu = Menu::default();
        let groups = s.children(&root)?;
        menu.titles = groups
            .iter()
            .filter_map(|g| g.CachedName().ok().map(|n| n.to_string()))
            .filter(|n| !n.is_empty())
            .collect();
        menu.items = if let Some(title) = title {
            let group = groups.iter().find(|g| g.CachedName().is_ok_and(|n| n.to_string() == title))?;
            let sub = s.expand(group, title)?;
            s.read(&sub, &[title.to_owned()], &mut menu)?
        } else {
            s.read(&root, &[], &mut menu)?
        };
        menu.complete = !s.truncated;
        (!menu.items.is_empty()).then_some(menu)
    })
}

pub fn invoke(handle: isize, pid: u32, path: Path) {
    std::thread::spawn(move || {
        if with_menu(handle, pid, |s, root| unsafe { s.perform(root, &path) }).is_none() {
            crate::log!("Claude menu: command unavailable at depth {}", path.len());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_preserve_names_and_symbols() {
        assert_eq!(split_label("Zoom In Ctrl++"), ("Zoom In", "Ctrl++"));
        assert_eq!(split_label("Back Alt+Left Arrow"), ("Back", "Alt+Left Arrow"));
        assert_eq!(split_label("Claude Help F1"), ("Claude Help", "F1"));
        assert_eq!(split_label("Show Logs in File Explorer"), ("Show Logs in File Explorer", ""));
    }

    #[test]
    fn commands_are_scoped_to_their_path() {
        let mut menu = Menu::default();
        let path = vec!["View".to_owned(), "Sidebar Ctrl+B".to_owned()];
        let item = menu.leaf(path.clone(), true, true);
        assert!(item.checked && !item.disabled);
        assert_eq!(menu.action(item.id), Some(path));
        assert_eq!(menu.action(0), None);
        assert_eq!(menu.action(204), None);
        menu.items.push(Item::new("View", 0).sub(vec![item]));
        assert!(!menu.select_group("Window"));
        assert!(menu.select_group("View"));
        assert_eq!(menu.items[0].shortcut, "Ctrl+B");
        assert_eq!(menu.action(menu.items[0].id).unwrap()[0], "View");
    }

    #[test]
    #[ignore]
    fn inspect_running_claude() {
        let app = unsafe { GetForegroundWindow() };
        let pid = target(app).expect("Bring Claude Desktop to the foreground");
        let start = Instant::now();
        let menu = snapshot(app.0 as isize, pid, None).expect("Claude menu");
        assert!(unsafe { GetPropW(app, EXPAND) }.0.is_null());
        println!("Read {} commands in {:?}", menu.paths.len(), start.elapsed());
        for item in &menu.items {
            println!(
                "{}: {} items, {} checked",
                item.label,
                item.sub.len(),
                item.sub.iter().filter(|s| s.checked).count()
            );
        }
        assert!(menu.items.iter().all(|item| !item.sub.is_empty()));
        assert!(menu.paths.iter().any(|path| path.len() >= 3));
        assert!(menu.paths.iter().any(|path| path.iter().any(|s| s == "Split View")));
        assert!(menu.paths.iter().any(|path| path.iter().any(|s| s == "Troubleshooting")));
    }
}
