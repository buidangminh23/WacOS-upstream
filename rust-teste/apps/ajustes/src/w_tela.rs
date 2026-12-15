//! Telas: o que vinha do Configurações do Windows (Sistema > Tela): escala (DisplayConfig, os pedidos -3/-4 que o
//! próprio Configurações usa), HDR (cor avançada), Night Shift (Luz noturna, o estado no CloudStore) e rotação.
#![allow(dead_code)]

use comum::windows::core::*;
use comum::windows::Win32::Devices::Display::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::Graphics::Gdi::*;
use comum::windows::Win32::System::Registry::HKEY_CURRENT_USER;
use comum::windows::Win32::UI::ColorSystem::*;
use comum::windows::Win32::UI::Controls::*;
use comum::windows::Win32::UI::WindowsAndMessaging::{
    SendMessageW, EDD_GET_DEVICE_INTERFACE_NAME, IDNO, IDYES, MB_ICONERROR, MB_OK,
};
use comum::*;

use crate::modelo::*;
use crate::paginas::*;
use crate::w_comum as wc;
use crate::{rebuild, set_setting, setting};

const SUPPORTS_VIRTUAL_MODE: u32 = 8;

fn source_mode_index(path: &DISPLAYCONFIG_PATH_INFO) -> usize {
    let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx };
    if path.flags & SUPPORTS_VIRTUAL_MODE != 0 {
        (index >> 16) as usize
    } else {
        index as usize
    }
}

struct DisplayConfiguration {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

impl DisplayConfiguration {
    fn read(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<Self> {
        let flags = flags | QDC_VIRTUAL_MODE_AWARE | QDC_VIRTUAL_REFRESH_RATE_AWARE;
        unsafe {
            for _ in 0..3 {
                let (mut path_count, mut mode_count) = (0, 0);
                GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count).ok().ok()?;
                let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
                let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
                match QueryDisplayConfig(
                    flags, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(),
                    None,
                ) {
                    ERROR_SUCCESS => {
                        paths.truncate(path_count as usize);
                        modes.truncate(mode_count as usize);
                        return Some(Self { paths, modes });
                    }
                    ERROR_INSUFFICIENT_BUFFER => continue,
                    _ => return None,
                }
            }
        }
        None
    }

    fn source_mode(&self, path: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_SOURCE_MODE> {
        let index = source_mode_index(path);
        let mode = self.modes.get(index)?;
        (mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
            .then(|| unsafe { mode.Anonymous.sourceMode })
    }

    fn set(&self, flags: SET_DISPLAY_CONFIG_FLAGS) -> bool {
        unsafe {
            SetDisplayConfig(
                Some(&self.paths), Some(&self.modes),
                flags | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_VIRTUAL_MODE_AWARE | SDC_VIRTUAL_REFRESH_RATE_AWARE,
            ) == 0
        }
    }
}

fn caminhos() -> Vec<(LUID, u32, LUID, u32)> {
    let Some(config) = DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS) else {
        return Vec::new();
    };
    ordered_paths(&config)
}

fn ordered_paths(config: &DisplayConfiguration) -> Vec<(LUID, u32, LUID, u32)> {
    let mut paths: Vec<_> = config.paths.iter().collect();
    paths.sort_by_key(|path| config.source_mode(path).is_none_or(|mode| {
        mode.position.x != 0 || mode.position.y != 0
    }));
    paths.iter().map(|p| (p.sourceInfo.adapterId, p.sourceInfo.id, p.targetInfo.adapterId, p.targetInfo.id)).collect()
}
/// a tela escolhida no popup "Tela" (com mais de um monitor); 0 = a principal
static TELA: Global<usize> = Global::new(0);
fn principal() -> Option<(LUID, u32, LUID, u32)> {
    let c = caminhos();
    c.get(*TELA.get()).or(c.first()).copied()
}
fn target_name(adapter: LUID, id: u32) -> Option<DISPLAYCONFIG_TARGET_DEVICE_NAME> {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: adapter,
            id,
        },
        ..Default::default()
    };
    (unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0).then_some(target)
}

fn nome_monitor(adapter: LUID, id: u32) -> String {
    target_name(adapter, id).map(|target| from_w(&target.monitorFriendlyDeviceName))
        .filter(|name| !name.is_empty()).unwrap_or_else(|| tr("Tela"))
}

fn source_name(adapter: LUID, id: u32) -> Option<DISPLAYCONFIG_SOURCE_DEVICE_NAME> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: adapter,
            id,
        },
        ..Default::default()
    };
    (unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0).then_some(source)
}

fn gdi_escolhida() -> Vec<u16> {
    principal().and_then(|(adapter, id, _, _)| source_name(adapter, id))
        .map(|source| source.viewGdiDeviceName.to_vec()).unwrap_or_default()
}

// ---- escala
pub const ESCALAS: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
#[repr(C)]
struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min_rel: i32,
    cur_rel: i32,
    max_rel: i32,
}
#[repr(C)]
struct DpiSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    rel: i32,
}
/// (índice atual, índice recomendado, índice máximo) em ESCALAS
pub fn escala() -> Option<(usize, usize, usize)> {
    let (ad, id, _, _) = principal()?;
    unsafe {
        let mut g = DpiGet { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(-3), size: std::mem::size_of::<DpiGet>() as u32, adapterId: ad, id }, min_rel: 0, cur_rel: 0, max_rel: 0 };
        if DisplayConfigGetDeviceInfo(&mut g.header) != 0 {
            return None;
        }
        let rec = g.min_rel.unsigned_abs() as i32;
        let cur = (rec + g.cur_rel).clamp(0, ESCALAS.len() as i32 - 1);
        let max = (rec + g.max_rel).clamp(0, ESCALAS.len() as i32 - 1);
        Some((cur as usize, rec as usize, max as usize))
    }
}
pub fn set_escala(idx: usize) -> bool {
    let Some((ad, id, _, _)) = principal() else { return false };
    let Some((_, rec, max)) = escala() else { return false };
    let idx = idx.min(max);
    unsafe {
        let s = DpiSet { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(-4), size: std::mem::size_of::<DpiSet>() as u32, adapterId: ad, id }, rel: idx as i32 - rec as i32 };
        DisplayConfigSetDeviceInfo(&s.header) == 0
    }
}

// ---- HDR
/// (aceita HDR, ligado)
pub fn hdr() -> Option<(bool, bool)> {
    let (_, _, adapter, id) = principal()?;
    display_hdr(adapter, id)
}

fn display_hdr(ad: LUID, id: u32) -> Option<(bool, bool)> {
    unsafe {
        let mut g = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, size: std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32, adapterId: ad, id }, ..Default::default() };
        if DisplayConfigGetDeviceInfo(&mut g.header) != 0 {
            return None;
        }
        let v = g.Anonymous.value;
        Some((v & 1 != 0 && v & 8 == 0, v & 2 != 0))
    }
}
pub fn set_hdr(on: bool) -> bool {
    let Some((_, _, ad, id)) = principal() else { return false };
    unsafe {
        let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE { header: DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, size: std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32, adapterId: ad, id }, ..Default::default() };
        s.Anonymous.value = on as u32;
        DisplayConfigSetDeviceInfo(&s.header) == 0
    }
}

// ---- Night Shift (Luz noturna do Windows)
pub const NL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate";
fn night_light_enabled(data: &[u8]) -> Option<bool> {
    if data.len() < 24 || !data.starts_with(b"CB") {
        return None;
    }
    match data[18] {
        0x13 => Some(false),
        0x15 if data.get(23..25) == Some(&[0x10, 0x00]) => Some(true),
        _ => None,
    }
}

pub fn luz_noturna() -> Option<bool> {
    night_light_enabled(&wc::binary(HKEY_CURRENT_USER, NL_KEY, "Data")?)
}
/// o mesmo que o Configurações grava: o tamanho do bloco interno (byte 18) passa de 0x13 para 0x15 com o campo
/// "10 00" no índice 23, e o carimbo de hora (bytes 10 a 14, varint de 5 bytes) muda para o Windows reler
pub fn set_luz_noturna(on: bool) -> bool {
    let Some(mut d) = wc::binary(HKEY_CURRENT_USER, NL_KEY, "Data") else { return false };
    let Some(ligada) = night_light_enabled(&d) else { return false };
    if on && !ligada {
        d[18] = 0x15;
        d.splice(23..23, [0x10u8, 0x00]);
    } else if !on && ligada {
        d[18] = 0x13;
        d.drain(23..25);
    }
    // carimbo: segundos desde 1970 em varint (7 bits por byte, o último sem o bit alto), 5 bytes
    if d[9] == 0x06 {
        let mut t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|x| x.as_secs()).unwrap_or(0);
        for k in 0..5 {
            let b = (t & 0x7F) as u8;
            t >>= 7;
            d[10 + k] = if k < 4 { b | 0x80 } else { b };
        }
    }
    wc::set_binary(HKEY_CURRENT_USER, NL_KEY, "Data", &d)
}

// ---- rotação
fn dm_atual() -> (Vec<u16>, DEVMODEW) {
    let mut nome = gdi_escolhida();
    unsafe {
        let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let mut k = 0;
        while nome.is_empty() && EnumDisplayDevicesW(PCWSTR::null(), k, &mut dd, 0).as_bool() {
            k += 1;
            if dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
                nome = dd.DeviceName.to_vec();
                break;
            }
        }
        let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        let p = if nome.is_empty() { PCWSTR::null() } else { PCWSTR(nome.as_ptr()) };
        let _ = EnumDisplaySettingsW(p, ENUM_CURRENT_SETTINGS, &mut dm);
        (nome, dm)
    }
}
/// 0 normal, 1 90°, 2 180°, 3 270°
pub fn rotacao() -> i32 {
    let (_, dm) = dm_atual();
    unsafe { dm.Anonymous1.Anonymous2.dmDisplayOrientation.0 as i32 }
}
pub fn set_rotacao(r: i32) -> bool {
    let (nome, mut dm) = dm_atual();
    unsafe {
        let cur = dm.Anonymous1.Anonymous2.dmDisplayOrientation.0 as i32;
        if cur == r {
            return true;
        }
        if (cur % 2) != (r % 2) {
            std::mem::swap(&mut dm.dmPelsWidth, &mut dm.dmPelsHeight);
        }
        dm.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(r as u32);
        dm.dmFields = DM_DISPLAYORIENTATION | DM_PELSWIDTH | DM_PELSHEIGHT;
        let p = if nome.is_empty() { PCWSTR::null() } else { PCWSTR(nome.as_ptr()) };
        ChangeDisplaySettingsExW(p, Some(&dm), None, CDS_UPDATEREGISTRY, None) == DISP_CHANGE_SUCCESSFUL
    }
}

/// as linhas da página Telas para a tela escolhida no cabeçalho (o nome GDI, \.\DISPLAY1): a escala, a rotação e o
/// HDR seguem a mesma tela que a resolução, sem o popup "Tela" à parte
pub fn linhas_da_tela(gdi: &str) -> Vec<Group> {
    let cs = caminhos();
    *TELA.get() = 0;
    for (i, c) in cs.iter().enumerate() {
        if source_name(c.0, c.1).is_some_and(|source| {
            from_w(&source.viewGdiDeviceName).eq_ignore_ascii_case(gdi)
        }) {
            *TELA.get() = i;
            break;
        }
    }
    linhas_com(false)
}
/// as linhas novas da página Telas (embaixo da resolução e do brilho)
pub fn linhas() -> Vec<Group> {
    linhas_com(true)
}
fn linhas_com(com_popup: bool) -> Vec<Group> {
    let mut gs = Vec::new();
    let mut rows = Vec::new();
    let cs = caminhos();
    if com_popup && cs.len() > 1 {
        // mais de um monitor: a escala, a rotação, o HDR valem para a tela escolhida aqui
        let nomes: Vec<String> = cs.iter().enumerate().map(|(i, c)| format!("{}{}", nome_monitor(c.2, c.3), if i == 0 { tr(" (principal)") } else { String::new() })).collect();
        let mut t = popup_v("Tela", nomes, || *TELA.get() as i32, |i| {
            *TELA.get() = i.max(0) as usize;
            rebuild();
        });
        t.literal_value = true;
        rows.push(t);
    }
    if let Some((_, rec, max)) = escala() {
        let opts: Vec<String> = ESCALAS[..=max].iter().enumerate().map(|(i, v)| if i == rec { cf!(tr("%d%% (recomendado)"), *v) } else { format!("{v}%") }).collect();
        rows.push(popup_v("Escala", opts, || escala().map(|x| x.0 as i32).unwrap_or(0), |i| {
            set_escala(i.max(0) as usize);
            rebuild();
        }));
    }
    rows.push(popup("Rotação", &["Padrão", "90°", "180°", "270°"], rotacao, |i| {
        let antes = rotacao();
        if i == antes || !wc::confirma("Girar a tela?", "A imagem da tela vai girar. Se não der para usar a tela assim, espere ou aperte Enter: a rotação anterior volta.") {
            rebuild();
            return;
        }
        if set_rotacao(i) && !wc::confirma("Manter esta rotação?", "Escolha Sim para manter a tela girada. Não (ou Enter) volta a rotação anterior.") {
            set_rotacao(antes);
        }
        rebuild();
    }));
    gs.push(g0(rows));
    let mut cor = Vec::new();
    if let Some((aceita, _)) = hdr() {
        if aceita {
            cor.push(toggle("Alto Alcance Dinâmico (HDR)", || hdr().map(|x| x.1).unwrap_or(false), |on| {
                set_hdr(on);
                rebuild();
            }, "Mostra mais brilho e cores em vídeos, jogos e apps com HDR."));
        }
    }
    if luz_noturna().is_some() {
        cor.push(toggle("Night Shift", || luz_noturna().unwrap_or(false), |on| {
            set_luz_noturna(on);
            rebuild();
        }, "Cores mais quentes na tela para diminuir a luz azul à noite."));
        cor.push(wc::so_windows("Agendar e intensidade do Night Shift", "ms-settings:nightlight", ""));
    }
    if !cor.is_empty() {
        gs.push(g(cor, "Cor", ""));
    }
    gs.push(g(vec![
        link("Várias telas e organização", || push_page("Várias telas e organização", arrangement), 0xE7F4, C_GRAY),
        link("Gráficos", || crate::paginas::push_page("Gráficos", graficos), 0xE7F4, C_GRAY),
        link("Perfil de cor", || push_page("Perfil de cor", color_profiles), 0xE790, C_GRAY),
    ], "Avançado", ""));
    let _ = (setting, set_setting);
    gs
}


const DISPLAY_CONFIRM_MS: usize = 15_000;

unsafe extern "system" fn display_confirm_timer(
    dialog: HWND, event: TASKDIALOG_NOTIFICATIONS, elapsed: WPARAM, _: LPARAM, _: isize,
) -> HRESULT {
    if event == TDN_TIMER && elapsed.0 >= DISPLAY_CONFIRM_MS {
        let _ = SendMessageW(dialog, TDM_CLICK_BUTTON.0 as u32, WPARAM(IDNO.0 as usize), LPARAM(0));
    }
    HRESULT(0)
}

fn keep_display_configuration() -> bool {
    let title = wz(&tr("Manter esta configuração de tela?"));
    let content = wz(&tr("A configuração anterior será restaurada após 15 segundos."));
    let options = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: crate::window(),
        dwFlags: TDF_CALLBACK_TIMER | TDF_ALLOW_DIALOG_CANCELLATION,
        dwCommonButtons: TDCBF_YES_BUTTON | TDCBF_NO_BUTTON,
        pszWindowTitle: pc(&title),
        pszMainInstruction: pc(&title),
        pszContent: pc(&content),
        nDefaultButton: IDNO.0,
        pfCallback: Some(display_confirm_timer),
        ..Default::default()
    };
    let mut button = 0;
    unsafe { TaskDialogIndirect(&options, Some(&mut button), None, None) }.is_ok()
        && button == IDYES.0
}

fn display_error(message: &str, title: &str) {
    app2d::message_box(&tr(message), &tr(title), MB_OK | MB_ICONERROR);
}

fn preview_display_configuration(apply: impl FnOnce() -> bool) {
    if crate::modo_foto() {
        return;
    }
    let title = "Várias telas e organização";
    let apply_error = "Não foi possível aplicar a configuração de tela.";
    let Some(previous) = DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS) else {
        display_error(apply_error, title);
        return;
    };
    if !previous.set(SDC_VALIDATE) || !apply() {
        display_error(apply_error, title);
    } else {
        let keep = keep_display_configuration();
        let saved = keep && DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS)
            .is_some_and(|config| config.set(SDC_APPLY | SDC_SAVE_TO_DATABASE));
        if !saved {
            if !previous.set(SDC_APPLY | SDC_SAVE_TO_DATABASE) {
                display_error("Não foi possível restaurar a configuração anterior.", title);
            } else if keep {
                display_error(apply_error, title);
            }
        }
    }
    rebuild();
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DisplaySourceId(LUID, u32);

#[derive(Clone, Copy)]
struct DisplaySource {
    id: DisplaySourceId,
    index: usize,
    mode: DISPLAYCONFIG_SOURCE_MODE,
    target_adapter: LUID,
    target_id: u32,
}

impl DisplaySource {
    fn name(self) -> String {
        nome_monitor(self.target_adapter, self.target_id)
    }

    fn is_primary(self) -> bool {
        self.mode.position == (POINTL { x: 0, y: 0 })
    }

    fn bounds(self) -> RECT {
        let POINTL { x, y } = self.mode.position;
        RECT { left: x, top: y, right: x + self.mode.width as i32, bottom: y + self.mode.height as i32 }
    }
}

fn display_sources(config: &DisplayConfiguration) -> Vec<DisplaySource> {
    let mut sources = Vec::<DisplaySource>::new();
    for path in &config.paths {
        let id = DisplaySourceId(path.sourceInfo.adapterId, path.sourceInfo.id);
        let Some(mode) = config.source_mode(path) else { continue };
        if !sources.iter().any(|source| source.id == id) {
            sources.push(DisplaySource {
                id, mode,
                index: source_mode_index(path),
                target_adapter: path.targetInfo.adapterId,
                target_id: path.targetInfo.id,
            });
        }
    }
    sources
}

fn apply_sources(config: &mut DisplayConfiguration, sources: &[DisplaySource]) -> bool {
    for source in sources {
        config.modes[source.index].Anonymous.sourceMode = source.mode;
    }
    config.set(SDC_VALIDATE) && config.set(SDC_APPLY)
}

fn recenter_sources(sources: &mut [DisplaySource], origin: POINTL) {
    for source in sources {
        source.mode.position.x -= origin.x;
        source.mode.position.y -= origin.y;
    }
}

fn set_primary_display(selected: DisplaySourceId) -> bool {
    let Some(mut config) = DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS) else { return false };
    let mut sources = display_sources(&config);
    let Some(source) = sources.iter().find(|source| source.id == selected) else { return false };
    let origin = source.mode.position;
    recenter_sources(&mut sources, origin);
    apply_sources(&mut config, &sources)
}

#[derive(Clone, Copy)]
enum DisplaySide { Left, Right, Above, Below }

impl DisplaySide {
    fn position(self, selected: DisplaySource, anchor: DisplaySource) -> POINTL {
        let anchor = anchor.bounds();
        let bounds = selected.bounds();
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        match self {
            Self::Left => POINTL { x: anchor.left - width, y: anchor.top },
            Self::Right => POINTL { x: anchor.right, y: anchor.top },
            Self::Above => POINTL { x: anchor.left, y: anchor.top - height },
            Self::Below => POINTL { x: anchor.left, y: anchor.bottom },
        }
    }
}

fn ranges_overlap(a0: i32, a1: i32, b0: i32, b1: i32) -> bool {
    a0 < b1 && b0 < a1
}

fn valid_arrangement(sources: &[DisplaySource]) -> bool {
    if sources.is_empty() {
        return false;
    }
    let bounds: Vec<_> = sources.iter().map(|source| source.bounds()).collect();
    let mut adjacent = vec![Vec::new(); bounds.len()];
    for (i, a) in bounds.iter().enumerate() {
        for (j, b) in bounds.iter().enumerate().skip(i + 1) {
            let x_overlap = ranges_overlap(a.left, a.right, b.left, b.right);
            let y_overlap = ranges_overlap(a.top, a.bottom, b.top, b.bottom);
            if x_overlap && y_overlap {
                return false;
            }
            if x_overlap && (a.bottom == b.top || b.bottom == a.top)
                || y_overlap && (a.right == b.left || b.right == a.left)
            {
                adjacent[i].push(j);
                adjacent[j].push(i);
            }
        }
    }
    let mut seen = vec![false; bounds.len()];
    let mut pending = vec![0];
    while let Some(i) = pending.pop() {
        if !seen[i] {
            seen[i] = true;
            pending.extend_from_slice(&adjacent[i]);
        }
    }
    seen.iter().all(|seen| *seen)
}

fn move_source(
    sources: &mut [DisplaySource], selected: DisplaySourceId, anchor: DisplaySourceId,
    side: DisplaySide,
) -> bool {
    let Some(index) = sources.iter().position(|source| source.id == selected) else { return false };
    let Some(anchor) = sources.iter().find(|source| source.id == anchor) else { return false };
    let source = sources[index];
    let position = side.position(source, *anchor);
    if source.mode.position == position {
        return false;
    }
    sources[index].mode.position = position;
    if source.is_primary() {
        recenter_sources(sources, position);
    }
    valid_arrangement(sources)
}

fn place_display(selected: DisplaySourceId, anchor: DisplaySourceId, side: DisplaySide) -> bool {
    let Some(mut config) = DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS) else { return false };
    let mut sources = display_sources(&config);
    move_source(&mut sources, selected, anchor, side) && apply_sources(&mut config, &sources)
}

pub fn arrangement() -> Page {
    let mut page = Page::default();
    let Some(config) = DisplayConfiguration::read(QDC_ONLY_ACTIVE_PATHS) else {
        page.groups.push(g0(vec![note("Indisponível")]));
        return page;
    };
    let sources = display_sources(&config);
    let active_mode = if sources.len() > 1 {
        "Estender telas"
    } else if config.paths.len() > 1 {
        "Duplicar telas"
    } else {
        "Somente uma tela"
    };
    let mut rows = vec![value_s("Modo de exibição", &tr(active_mode))];
    let available = DisplayConfiguration::read(QDC_ALL_PATHS).map(|config| {
        let mut targets: Vec<_> = config.paths.iter().filter(|path| path.targetInfo.targetAvailable.as_bool())
            .map(|path| (path.targetInfo.adapterId, path.targetInfo.id)).collect();
        targets.sort_by_key(|(adapter, id)| (adapter.HighPart, adapter.LowPart, *id));
        targets.dedup();
        targets.len()
    });
    if available.is_some_and(|count| count > 1) {
        for (label, flag) in [("Duplicar telas", SDC_TOPOLOGY_CLONE), ("Estender telas", SDC_TOPOLOGY_EXTEND)] {
            if active_mode != label && unsafe { SetDisplayConfig(None, None, SDC_VALIDATE | flag) } == 0 {
                rows.push(button(label, "Alterar", move || preview_display_configuration(|| unsafe {
                    SetDisplayConfig(None, None, SDC_APPLY | flag) == 0
                }), ""));
            }
        }
    }
    page.groups.push(g0(rows));

    if sources.len() < 2 || sources.len() != config.paths.len() || !valid_arrangement(&sources) {
        return page;
    }
    let paths = ordered_paths(&config);
    let selected = paths.get(*TELA.get()).map(|path| DisplaySourceId(path.0, path.1));
    let selected = sources.iter().find(|source| Some(source.id) == selected).unwrap_or(&sources[0]);
    let id = selected.id;
    let position = selected.mode.position;
    let mut rows = vec![
        display_selector(&paths),
        value_s("Posição", &format!("({}, {})", position.x, position.y)),
    ];
    if !selected.is_primary() {
        rows.push(button("Definir como tela principal", "Alterar",
            move || preview_display_configuration(|| set_primary_display(id)), ""));
    }
    page.groups.push(g(rows, "Organização das telas", ""));
    for anchor in sources.iter().filter(|anchor| anchor.id != id) {
        let anchor_id = anchor.id;
        let options = [
            ("À esquerda", DisplaySide::Left), ("À direita", DisplaySide::Right),
            ("Acima", DisplaySide::Above), ("Abaixo", DisplaySide::Below),
        ];
        let rows = options.into_iter().filter_map(|(label, side)| {
            if !move_source(&mut sources.clone(), id, anchor_id, side) {
                return None;
            }
            Some(button(label, "Alterar", move || {
                preview_display_configuration(|| place_display(id, anchor_id, side));
            }, ""))
        }).collect::<Vec<_>>();
        if !rows.is_empty() {
            page.groups.push(g(rows, &format!("{} {}", tr("Mover em relação a"), anchor.name()), ""));
        }
    }
    page
}


const ICC_MONITOR_CLASS: u32 = u32::from_be_bytes(*b"mntr");

fn color_profile_subtype(adapter: LUID, target: u32) -> COLORPROFILESUBTYPE {
    if display_hdr(adapter, target).is_some_and(|(_, enabled)| enabled) {
        CPST_EXTENDED_DISPLAY_COLOR_MODE
    } else {
        CPST_STANDARD_DISPLAY_COLOR_MODE
    }
}

fn current_color_profile(
    scope: WCS_PROFILE_MANAGEMENT_SCOPE, adapter: LUID, source: u32, subtype: COLORPROFILESUBTYPE,
) -> Option<String> {
    unsafe {
        let profile = ColorProfileGetDisplayDefault(scope, adapter, source, CPT_ICC, subtype).ok()?;
        if profile.is_null() {
            return None;
        }
        let name = profile.to_string().ok();
        let _ = LocalFree(HLOCAL(profile.0.cast()));
        name
    }
}

fn associated_color_profiles(
    scope: WCS_PROFILE_MANAGEMENT_SCOPE, adapter: LUID, source: u32,
) -> Vec<String> {
    let mut list = std::ptr::null_mut();
    let mut count = 0;
    unsafe {
        if ColorProfileGetDisplayList(scope, adapter, source, &mut list, &mut count).is_err() || list.is_null() {
            return Vec::new();
        }
        let names = std::slice::from_raw_parts(list, count as usize).iter()
            .filter_map(|name| (!name.is_null()).then(|| name.to_string().ok()).flatten())
            .collect();
        let _ = LocalFree(HLOCAL(list.cast()));
        names
    }
}

fn installed_color_profiles(scope: WCS_PROFILE_MANAGEMENT_SCOPE) -> Vec<String> {
    let filter = ENUMTYPEW {
        dwSize: std::mem::size_of::<ENUMTYPEW>() as u32,
        dwVersion: ENUM_TYPE_VERSION,
        dwFields: ET_DEVICECLASS,
        dwDeviceClass: ICC_MONITOR_CLASS,
        ..Default::default()
    };
    unsafe {
        let mut size = 0;
        if !WcsEnumColorProfilesSize(scope, &filter, &mut size).as_bool() || size == 0 {
            return Vec::new();
        }
        let mut bytes = vec![0; size as usize];
        if !WcsEnumColorProfiles(scope, &filter, &mut bytes, None).as_bool() {
            return Vec::new();
        }
        let chars: Vec<_> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        chars.split(|ch| *ch == 0).take_while(|part| !part.is_empty())
            .map(String::from_utf16_lossy).collect()
    }
}

fn profile_device_key(
    source_adapter: LUID, source: u32, adapter: LUID, target: u32,
) -> Option<Vec<u16>> {
    let gdi = source_name(source_adapter, source)?.viewGdiDeviceName;
    let target = target_name(adapter, target)?;
    let target_path = from_w(&target.monitorDevicePath);
    if target_path.is_empty() {
        return None;
    }
    unsafe {
        for index in 0.. {
            let mut device = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !EnumDisplayDevicesW(pc(&gdi), index, &mut device, EDD_GET_DEVICE_INTERFACE_NAME).as_bool() {
                return None;
            }
            if from_w(&device.DeviceID).eq_ignore_ascii_case(&target_path) {
                return EnumDisplayDevicesW(pc(&gdi), index, &mut device, 0).as_bool()
                    .then(|| device.DeviceKey.to_vec());
            }
        }
    }
    None
}

fn is_icc_profile(profile: &str) -> bool {
    std::path::Path::new(profile)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("icc") || ext.eq_ignore_ascii_case("icm"))
}

fn profile_file_name(profile: &str) -> &str {
    std::path::Path::new(profile).file_name().and_then(std::ffi::OsStr::to_str).unwrap_or(profile)
}

fn apply_color_profile(
    source_adapter: LUID, source: u32, adapter: LUID, target: u32, name: &str,
) -> bool {
    let current = WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER;
    let subtype = color_profile_subtype(adapter, target);
    let profile = wz(profile_file_name(name));
    unsafe {
        let Ok(scope) = ColorProfileGetDisplayUserScope(adapter, source) else { return false };
        let key = if scope != current {
            let Some(key) = profile_device_key(source_adapter, source, adapter, target) else { return false };
            if !WcsSetUsePerUserProfiles(pc(&key), ICC_MONITOR_CLASS, true).as_bool() {
                return false;
            }
            Some(key)
        } else {
            None
        };
        let changed = ColorProfileSetDisplayDefaultAssociation(current, pc(&profile), CPT_ICC, subtype, adapter, source).is_ok()
            || ColorProfileAddDisplayAssociation(
                current, pc(&profile), adapter, source, true, subtype == CPST_EXTENDED_DISPLAY_COLOR_MODE,
            ).is_ok();
        let effective = changed && current_color_profile(current, adapter, source, subtype)
            .is_some_and(|selected| profile_file_name(&selected).eq_ignore_ascii_case(profile_file_name(name)));
        if !effective {
            if let Some(key) = key {
                let _ = WcsSetUsePerUserProfiles(pc(&key), ICC_MONITOR_CLASS, false);
            }
        }
        effective
    }
}

fn display_selector(paths: &[(LUID, u32, LUID, u32)]) -> Row {
    let names: Vec<_> = paths.iter().map(|path| nome_monitor(path.2, path.3)).collect();
    let labels = names.iter().enumerate().map(|(i, name)| {
        if names.iter().filter(|other| *other == name).count() > 1 {
            format!("{name} ({})", i + 1)
        } else {
            name.clone()
        }
    }).collect();
    let active = paths.get(*TELA.get()).map_or(0, |_| *TELA.get() as i32);
    let mut row = popup_v("Tela", labels, move || active, |index| {
        *TELA.get() = index as usize;
        rebuild();
    });
    row.literal_value = true;
    row
}

pub fn color_profiles() -> Page {
    let mut page = Page::default();
    let paths = caminhos();
    let Some(&(source_adapter, source, adapter, target)) = paths.get(*TELA.get()).or_else(|| paths.first()) else {
        page.groups.push(g0(vec![note("Indisponível")]));
        return page;
    };
    let Ok(scope) = (unsafe { ColorProfileGetDisplayUserScope(adapter, source) }) else {
        page.groups.push(g0(vec![note("Indisponível")]));
        return page;
    };
    let subtype = color_profile_subtype(adapter, target);
    let current = current_color_profile(scope, adapter, source, subtype);
    let mut names = associated_color_profiles(scope, adapter, source);
    if subtype == CPST_STANDARD_DISPLAY_COLOR_MODE {
        names.extend(installed_color_profiles(WCS_PROFILE_MANAGEMENT_SCOPE_SYSTEM_WIDE));
        if scope == WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER {
            names.extend(installed_color_profiles(scope));
        }
    }
    names.retain(|name| is_icc_profile(name));
    names.sort_by_key(|name| profile_file_name(name).to_lowercase());
    names.dedup_by(|a, b| profile_file_name(a).eq_ignore_ascii_case(profile_file_name(b)));

    let mut info = Vec::new();
    if paths.len() > 1 {
        info.push(display_selector(&paths));
    }
    info.push(value_s("Perfil atual", current.as_deref().map(profile_file_name).unwrap_or(&tr("Padrão"))));
    if scope == WCS_PROFILE_MANAGEMENT_SCOPE_CURRENT_USER {
        info.push(button("Usar perfil do sistema", "Alterar", move || {
            if crate::modo_foto() {
                return;
            }
            let reset = profile_device_key(source_adapter, source, adapter, target).is_some_and(|key| unsafe {
                WcsSetUsePerUserProfiles(pc(&key), ICC_MONITOR_CLASS, false).as_bool()
            });
            if !reset {
                display_error("Não foi possível alterar o perfil de cor.", "Perfil de cor");
            }
            rebuild();
        }, ""));
    }
    page.groups.push(g0(info));
    let current_file = current.as_deref().map(profile_file_name);
    let mut rows: Vec<_> = names.into_iter().filter(|name| {
        !current_file.is_some_and(|active| profile_file_name(name).eq_ignore_ascii_case(active))
    }).map(|name| {
        let label = profile_file_name(&name).to_string();
        button(&label, "Usar perfil", move || {
            if crate::modo_foto() {
                return;
            }
            if !apply_color_profile(source_adapter, source, adapter, target, &name) {
                display_error("Não foi possível alterar o perfil de cor.", "Perfil de cor");
            }
            rebuild();
        }, "")
    }).collect();
    if rows.is_empty() && current.is_none() {
        rows.push(note("Nenhum perfil de cor disponível para esta tela."));
    }
    if !rows.is_empty() {
        page.groups.push(g0(rows));
    }
    page
}

// ---- Gráficos: a placa de vídeo de cada app (HKCU\Software\Microsoft\DirectX\UserGpuPreferences, "GpuPreference=N;")
const GPU: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
fn gpu_valores() -> Vec<(String, String)> {
    use comum::windows::Win32::System::Registry::*;
    let mut r = Vec::new();
    unsafe {
        let mut h = HKEY::default();
        let k = wz(GPU);
        if RegOpenKeyExW(HKEY_CURRENT_USER, pc(&k), 0, KEY_READ, &mut h).is_err() {
            return r;
        }
        let mut i = 0;
        loop {
            let mut nome = [0u16; 1024];
            let mut nn = nome.len() as u32;
            let mut dado = [0u16; 512];
            let mut nd = (dado.len() * 2) as u32;
            let mut tipo = 0u32;
            if RegEnumValueW(h, i, PWSTR(nome.as_mut_ptr()), &mut nn, None, Some(&mut tipo), Some(dado.as_mut_ptr() as *mut u8), Some(&mut nd)).is_err() {
                break;
            }
            i += 1;
            if tipo == REG_SZ.0 {
                r.push((String::from_utf16_lossy(&nome[..nn as usize]), from_w(&dado)));
            }
        }
        let _ = RegCloseKey(h);
    }
    r
}
/// 0 deixar o Windows decidir, 1 economia de energia, 2 alto desempenho
fn gpu_pref(dado: &str) -> i32 {
    dado.split(';').find_map(|p| p.trim().strip_prefix("GpuPreference=")).and_then(|v| v.parse().ok()).unwrap_or(0)
}
fn set_gpu_pref(exe: &str, v: i32) {
    let atual = gpu_valores().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(exe)).map(|x| x.1).unwrap_or_default();
    let mut partes: Vec<String> = atual.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty() && !p.starts_with("GpuPreference=")).collect();
    partes.insert(0, format!("GpuPreference={v}"));
    wc::set_sz(comum::windows::Win32::System::Registry::HKEY_CURRENT_USER, GPU, exe, &format!("{};", partes.join(";")));
}
fn escolhe_exe() -> Option<String> {
    use comum::windows::Win32::System::Com::*;
    use comum::windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use comum::windows::Win32::UI::Shell::*;
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let (n, f) = (wz(&tr("Aplicativos")), wz("*.exe"));
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: pc(&n), pszSpec: pc(&f) }]);
        d.Show(crate::window()).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = from_w(p.as_wide());
        CoTaskMemFree(Some(p.0 as *const std::ffi::c_void));
        Some(s)
    }
}
pub fn graficos() -> Page {
    let mut p = Page::default();
    const OPC: [&str; 3] = ["Deixar o Windows decidir", "Economia de energia", "Alto desempenho"];
    let mut gr = g(vec![], "Placa de vídeo por aplicativo", "Alto desempenho usa a placa de vídeo dedicada, quando houver. Vale na próxima vez que o app abrir.");
    let mut lista = gpu_valores();
    lista.sort_by_key(|(n, _)| crate::w_comum::nome_exe(n).to_lowercase());
    for (exe, _) in lista {
        let (e1, e2) = (exe.clone(), exe.clone());
        let mut r = popup(&crate::w_comum::nome_exe(&exe), &OPC, move || gpu_valores().into_iter().find(|(n, _)| *n == e1).map(|x| gpu_pref(&x.1)).unwrap_or(0), move |i| {
            set_gpu_pref(&e2, i.clamp(0, 2));
            rebuild();
        });
        r.detail = String::new(); // o Mac mostra só o nome (o caminho inteiro estourava a linha)
        r.literal_value = true;
        gr.rows.push(r);
    }
    if gr.rows.is_empty() {
        gr.rows.push(note("Nenhum aplicativo com preferência."));
    }
    gr.rows.push(button("Adicionar um aplicativo", "Escolher…", || {
        if let Some(exe) = escolhe_exe() {
            set_gpu_pref(&exe, 2);
            rebuild();
        }
    }, ""));
    p.groups.push(gr);
    p.groups.push(g0(vec![wc::so_windows("HDR automático e jogos em janela", "ms-settings:display-advancedgraphics", "Otimizações para jogos em janela, HDR automático e a placa padrão")]));
    p
}


#[cfg(test)]
mod arrangement_tests {
    use super::*;

    #[test]
    fn truncated_night_light_state_is_not_editable() {
        let mut data = vec![0u8; 24];
        data[..2].copy_from_slice(b"CB");
        data[18] = 0x15;
        data[23] = 0x10;
        assert_eq!(night_light_enabled(&data), None);
        data.push(0);
        assert_eq!(night_light_enabled(&data), Some(true));
        data[18] = 0x13;
        data.drain(23..25);
        data.push(0);
        assert_eq!(night_light_enabled(&data), Some(false));
    }

    #[test]
    fn color_picker_limits_choices_to_icc_profiles() {
        assert!(is_icc_profile("sRGB.icm"));
        assert!(is_icc_profile("Monitor.ICC"));
        assert!(!is_icc_profile("D65.camp"));
        assert!(!is_icc_profile("Graphics.gmmp"));
        assert!(!is_icc_profile("wsRGB.cdmp"));
    }

    fn screen(id: u32, x: i32, y: i32, width: u32, height: u32) -> DisplaySource {
        DisplaySource {
            id: DisplaySourceId(LUID::default(), id),
            index: id as usize,
            mode: DISPLAYCONFIG_SOURCE_MODE {
                position: POINTL { x, y }, width, height, ..Default::default()
            },
            target_adapter: LUID::default(),
            target_id: id,
        }
    }

    #[test]
    fn changing_primary_keeps_relative_display_positions() {
        let mut sources = [screen(0, 0, 0, 1920, 1080), screen(1, 1920, -100, 2560, 1440)];
        let origin = sources[1].mode.position;
        recenter_sources(&mut sources, origin);
        assert_eq!(sources[0].mode.position, POINTL { x: -1920, y: 100 });
        assert!(sources[1].is_primary());
        assert!(valid_arrangement(&sources));
    }

    #[test]
    fn moving_primary_keeps_it_at_the_origin() {
        let mut sources = [screen(0, 0, 0, 1920, 1080), screen(1, 1920, 0, 2560, 1440)];
        let (selected, anchor) = (sources[0].id, sources[1].id);
        assert!(move_source(&mut sources, selected, anchor, DisplaySide::Below));
        assert!(sources[0].is_primary());
        assert_eq!(sources[1].mode.position, POINTL { x: 0, y: -1440 });
    }

    #[test]
    fn arranging_screens_requires_a_shared_edge_and_no_overlap() {
        let first = screen(0, 0, 0, 1920, 1080);
        let second = screen(1, 1920, 0, 2560, 1440);
        let third = screen(2, 4480, 0, 1920, 1080);
        assert!(valid_arrangement(&[first, second, third]));
        assert!(!valid_arrangement(&[first, third]));
        assert!(!valid_arrangement(&[first, screen(1, 1919, 0, 2560, 1440)]));
        assert!(!valid_arrangement(&[first, screen(1, 1920, 1080, 2560, 1440)]));
    }

    #[test]
    fn virtual_paths_read_source_mode_from_upper_half() {
        let mut path = DISPLAYCONFIG_PATH_INFO::default();
        path.sourceInfo.Anonymous.modeInfoIdx = 5;
        assert_eq!(source_mode_index(&path), 5);
        path.flags = SUPPORTS_VIRTUAL_MODE;
        path.sourceInfo.Anonymous.modeInfoIdx = (3 << 16) | 21;
        assert_eq!(source_mode_index(&path), 3);
    }
}
