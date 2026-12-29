//! Instalar, atualizar e desinstalar pelo winget (fonte `msstore` para os apps da Store, `winget` para o resto),
//! uma operação por vez, com o progresso lido da saída dele (a barra "██▒▒ 12.0 MB / 50.0 MB" ou "45%").
//! O estado (apps da Store instalados e atualizações disponíveis) vem das tabelas do `winget list` e `winget upgrade`.
//! Nada de conta nem senha: app pago, ou que o winget não consegue pegar sem conta, abre na Microsoft Store.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use comum::windows::core::*;
use comum::windows::Win32::Foundation::*;
use comum::windows::Win32::System::Com::*;
use comum::windows::Win32::UI::Shell::*;
use comum::windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_WINGET: u32 = WM_APP + 41;
const SEM_JANELA: u32 = 0x0800_0000;
const INVALID_WINGET_ARGUMENTS: u32 = 0x8A15_0002;
const PORTABLE_INSTALL_FAILED: u32 = 0x8A15_0052;
const UV_PACKAGE: &str = "astral-sh.uv_Microsoft.Winget.Source_8wekyb3d8bbwe";
const UV_EXECUTABLES: [&str; 3] = ["uv.exe", "uvx.exe", "uvw.exe"];

#[derive(Clone, Debug, Default)]
pub struct Atualizacao {
    pub nome: String,
    pub id: String,
    pub versao: String,
    pub disponivel: String,
    pub fonte: String,
    /// o executável/ícone do programa instalado (DisplayIcon do registro), para o ícone na lista
    pub icone: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao {
    Instalar,
    Atualizar,
    Desinstalar,
}

pub enum Resposta {
    /// pfns: famílias de pacote instaladas (o mesmo registro que a Store lê); programas: nomes em Programas e Recursos
    Estado { instalados: HashSet<String>, nomes: Vec<(String, String)>, atualizacoes: Option<Vec<Atualizacao>>, pfns: HashSet<String>, programas: HashSet<String> },
    Progresso { id: String, frac: f32, fase: String },
    Fim { id: String, acao: Acao, ok: bool, msg: String },
    Aberto { id: String, ok: bool },
}

static JANELA: AtomicUsize = AtomicUsize::new(0);
pub fn janela(h: HWND) {
    JANELA.store(h.0 as usize, Ordering::SeqCst);
}
fn enviar(r: Resposta) {
    let h = JANELA.load(Ordering::SeqCst);
    let p = Box::into_raw(Box::new(r));
    unsafe {
        if h == 0 || PostMessageW(HWND(h as *mut _), WM_WINGET, WPARAM(0), LPARAM(p as isize)).is_err() {
            drop(Box::from_raw(p));
        }
    }
}

// ---- rodar o winget
fn winget(args: &[&str]) -> Option<std::process::Child> {
    let mut c = Command::new("winget");
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(SEM_JANELA);
    c.env("NO_COLOR", "1");
    c.spawn().ok()
}
// A stalled package must not monopolize the only queue worker.
const OP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2 * 60 * 60);
const TIMEOUT_MSG: &[u8] = b"winget: tempo limite excedido";

fn pipe_output(mut child: std::process::Child, timeout: std::time::Duration, mut consume: impl FnMut(&str)) -> (bool, Vec<u8>) {
    let start = std::time::Instant::now();
    let mut out = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut output = Vec::new();
    loop {
        if start.elapsed() >= timeout {
            let _ = child.kill();
            return (false, TIMEOUT_MSG.to_vec());
        }
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(data) => {
                consume(&String::from_utf8_lossy(&data));
                output.extend_from_slice(&data);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match child.try_wait() {
                Ok(Some(status)) => return (status.success(), output),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(_) => return (false, output),
            }
        }
    }
}

fn saida(args: &[&str]) -> String {
    let Some(ch) = winget(args) else { return String::new() };
    let (_, b) = pipe_output(ch, std::time::Duration::from_secs(120), |_| {});
    String::from_utf8_lossy(&b).into_owned()
}

/// largura na tela (o winget alinha as colunas pela largura: CJK e emoji ocupam 2)
fn larg(c: char) -> usize {
    let u = c as u32;
    if (0x1100..=0x115F).contains(&u) || (0x2E80..=0xA4CF).contains(&u) || (0xAC00..=0xD7A3).contains(&u) || (0xF900..=0xFAFF).contains(&u) || (0xFE30..=0xFE4F).contains(&u) || (0xFF00..=0xFF60).contains(&u) || (0xFFE0..=0xFFE6).contains(&u) || (0x1F300..=0x1FAFF).contains(&u) || (0x20000..=0x3FFFD).contains(&u) {
        2
    } else {
        1
    }
}
/// as colunas de uma tabela do winget (cabeçalho, linha de traços, linhas); o texto das colunas pela posição
pub fn tabela(t: &str) -> Vec<Vec<String>> {
    // só o que vem depois do último \r de cada linha (o spinner "- \ | /" fica antes)
    let linhas: Vec<String> = t.split('\n').map(|l| l.rsplit('\r').find(|p| !p.trim().is_empty()).unwrap_or("").to_string()).collect();
    let Some(k) = linhas.iter().position(|l| l.trim_start().starts_with("---") && l.trim().chars().all(|c| c == '-')) else { return Vec::new() };
    if k == 0 {
        return Vec::new();
    }
    let cab: Vec<char> = linhas[k - 1].chars().collect();
    let mut ini = Vec::new();
    let mut col = 0usize;
    let mut antes_espaco = true;
    for &c in &cab {
        if c != ' ' && antes_espaco {
            ini.push(col);
        }
        antes_espaco = c == ' ';
        col += larg(c);
    }
    let mut v = Vec::new();
    for l in &linhas[k + 1..] {
        if l.trim().is_empty() {
            break;
        }
        if l.contains("--include-unknown") {
            continue;
        }
        let mut campos = vec![String::new(); ini.len()];
        let mut col = 0usize;
        for c in l.chars() {
            let i = ini.iter().rposition(|&s| col >= s).unwrap_or(0);
            campos[i].push(c);
            col += larg(c);
        }
        let campos: Vec<String> = campos.into_iter().map(|s| s.trim().to_string()).collect();
        if campos.len() >= 2
            && !campos[0].is_empty()
            && !campos[1].is_empty()
            && !campos[1].contains(char::is_whitespace)
            && campos.get(2).is_none_or(|version| !version.is_empty())
        {
            v.push(campos);
        }
    }
    v
}

fn scan_upgrades() -> Option<Vec<Atualizacao>> {
    let args = ["upgrade", "--accept-source-agreements", "--disable-interactivity", "--output-locale", "en-US"];
    let mut output = winget(&args)?.wait_with_output().ok()?;
    if output.status.code().is_some_and(|code| code as u32 == INVALID_WINGET_ARGUMENTS) {
        output = winget(&args[..3])?.wait_with_output().ok()?;
    }
    upgrade_scan_result(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

fn upgrade_scan_result(success: bool, stdout: &str, stderr: &str) -> Option<Vec<Atualizacao>> {
    if !success || !sem_vt(stderr).trim().is_empty() {
        return None;
    }
    let output = sem_vt(stdout).replace("\r\n", "\n");
    if output.split(['\r', '\n']).map(str::trim_start).any(|line| {
        line.starts_with("Failed when searching source")
            || line.starts_with("Failed when opening source")
            || line.starts_with("Failed in attempting to update the source")
    }) {
        return None;
    }
    let updates: Vec<_> = output.split("\n\n").flat_map(tabela)
        .filter(|row| row.len() >= 4 && !row[3].is_empty())
        .map(|row| Atualizacao {
            nome: row[0].clone(),
            id: row[1].clone(),
            versao: row[2].clone(),
            disponivel: row[3].clone(),
            fonte: row.get(4).cloned().unwrap_or_default(),
            icone: String::new(),
        })
        .collect();
    if !updates.is_empty() {
        return Some(updates);
    }

    let mut confirmed_empty = false;
    for line in output.split(['\r', '\n']).map(str::trim).filter(|line| !line.is_empty()) {
        match line {
            "No installed package found matching input criteria." | "No applicable upgrade found." | "No available upgrade found." => {
                confirmed_empty = true;
            }
            "-" | "\\" | "|" | "/" => {}
            line if line.starts_with(|c: char| c.is_ascii_digit())
                && (line.contains("--include-unknown") || line.contains("--include-pinned")) => {}
            _ => return None,
        }
    }
    confirmed_empty.then_some(updates)
}

/// apps da Store instalados (ids) e as atualizações; manda Resposta::Estado
pub fn atualizar_estado() {
    std::thread::spawn(|| {
        // um winget por vez: o "upgrade" rodando junto com uma instalação voltava vazio
        let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let l = saida(&["list", "--source", "msstore", "--accept-source-agreements", "--disable-interactivity"]);
        let mut inst = HashSet::new();
        let mut nomes = Vec::new();
        for c in tabela(&l) {
            inst.insert(c[1].to_uppercase());
            nomes.push((c[1].to_uppercase(), c[0].clone()));
        }
        let mut at = scan_upgrades();
        let icones = icones_instalados();
        let mut shortcuts = None;
        for u in at.iter_mut().flatten() {
            let n = u.nome.trim_end_matches('…').to_lowercase();
            if let Some((_, ic)) = icones.iter().find(|(name, icon)| name == &n && !icon.is_empty()) {
                u.icone = ic.clone();
            } else if let Some(icon) = shortcuts.get_or_insert_with(start_menu_shortcuts).get(&n) {
                u.icone = icon.clone();
            } else if n.len() >= 4 && !icones.iter().any(|(name, _)| name == &n) {
                let mut related = icones.iter().filter(|(name, icon)| {
                    !icon.is_empty() && (name.starts_with(&n) || n.starts_with(name.as_str()))
                });
                if let Some((_, icon)) = related.next() {
                    if related.all(|(_, other)| other == icon) {
                        u.icone = icon.clone();
                    }
                }
            }
        }
        let programas = icones.iter().map(|(d, _)| d.clone()).collect();
        enviar(Resposta::Estado { instalados: inst, nomes, atualizacoes: at, pfns: pacotes(), programas });
    });
}

/// as famílias de pacote (PFN, em minúsculas) instaladas para o usuário: o repositório de pacotes do AppModel, que é o
/// que a Store consulta. "5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm" -> "5319275a.whatsappdesktop_cv1g1gvanyjgm"
fn pacotes() -> HashSet<String> {
    use comum::windows::Win32::System::Registry::*;
    let mut v = HashSet::new();
    unsafe {
        let b = comum::wz(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages");
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, comum::pc(&b), 0, KEY_READ, &mut h).is_err() {
            return v;
        }
        let mut i = 0u32;
        loop {
            let mut nome = [0u16; 512];
            let mut n = nome.len() as u32;
            if RegEnumKeyExW(h, i, PWSTR(nome.as_mut_ptr()), &mut n, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            i += 1;
            let full = String::from_utf16_lossy(&nome[..n as usize]).to_lowercase();
            let partes: Vec<&str> = full.split('_').collect();
            if partes.len() >= 5 {
                v.insert(format!("{}_{}", partes[0], partes[partes.len() - 1]));
            }
        }
        let _ = RegCloseKey(h);
    }
    v
}

fn registered_icon(display_icon: &str, location: &str, name: &str) -> Option<PathBuf> {
    let display_path = display_icon
        .rsplit_once(',')
        .filter(|(_, index)| index.trim().parse::<i32>().is_ok())
        .map_or(display_icon, |(path, _)| path);
    let display_path = Path::new(display_path.trim().trim_matches('"'));
    if display_path.is_absolute() && display_path.is_file() {
        return Some(display_path.to_path_buf());
    }
    let location = Path::new(location.trim().trim_matches('"'));
    if !location.is_absolute() {
        return None;
    }
    let app_icon = location.join("app.ico");
    if app_icon.is_file() {
        return Some(app_icon);
    }
    let file = Path::new(name).file_name()?;
    if file != name {
        return None;
    }
    let exe = location.join(format!("{name}.exe"));
    exe.is_file().then_some(exe)
}

fn start_menu_shortcuts() -> HashMap<String, String> {
    let roots = [FOLDERID_Programs, FOLDERID_CommonPrograms].into_iter().filter_map(|folder| unsafe {
        let path = SHGetKnownFolderPath(&folder, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let dir = PathBuf::from(comum::from_pcwstr(PCWSTR(path.0)));
        CoTaskMemFree(Some(path.0.cast()));
        Some((dir, 0))
    });
    let mut entries: VecDeque<_> = roots.collect();
    let mut shortcuts = HashMap::new();
    while let Some((dir, depth)) = entries.pop_front() {
        let Ok(contents) = std::fs::read_dir(dir) else { continue };
        for entry in contents.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() && depth < 4 {
                entries.push_back((path, depth + 1));
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) {
                if let Some(name) = path.file_stem() {
                    shortcuts.entry(name.to_string_lossy().to_lowercase())
                        .or_insert_with(|| path.to_string_lossy().into_owned());
                }
            }
        }
    }
    shortcuts
}

/// (nome em minúsculas, ícone) dos programas em Programas e Recursos (HKLM 64/32 bits e HKCU)
fn icones_instalados() -> Vec<(String, String)> {
    use comum::windows::Win32::System::Registry::*;
    let mut v = Vec::new();
    let base = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    for (raiz, flag) in [(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, REG_SAM_FLAGS(0))] {
        unsafe {
            let mut h = HKEY::default();
            let b = comum::wz(base);
            if RegOpenKeyExW(raiz, comum::pc(&b), 0, KEY_READ | flag, &mut h).is_err() {
                continue;
            }
            let mut i = 0u32;
            loop {
                let mut nome = [0u16; 256];
                let mut n = nome.len() as u32;
                if RegEnumKeyExW(h, i, PWSTR(nome.as_mut_ptr()), &mut n, None, PWSTR::null(), None, None).is_err() {
                    break;
                }
                i += 1;
                let ler = |valor: &str| -> String {
                    let mut buf = [0u16; 1024];
                    let mut tam = (buf.len() * 2) as u32;
                    let v_ = comum::wz(valor);
                    if RegGetValueW(h, PCWSTR(nome.as_ptr()), comum::pc(&v_), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut tam)).is_ok() {
                        comum::from_w(&buf)
                    } else {
                        String::new()
                    }
                };
                let dn = ler("DisplayName");
                if dn.is_empty() {
                    continue;
                }
                let ic = registered_icon(&ler("DisplayIcon"), &ler("InstallLocation"), &dn)
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default();
                v.push((dn.to_lowercase(), ic));
            }
            let _ = RegCloseKey(h);
        }
    }
    v
}

#[cfg(test)]
mod update_list_tests {
    use super::{registered_icon, tabela, upgrade_scan_result};

    #[test]
    fn update_table_keeps_discord_and_rejects_winget_footer_after_short_columns() {
        let output = concat!(
            "Name    Id              Version  Available Source\r\n",
            "-------------------------------------------------\r\n",
            "Discord Discord.Discord 1.0.9273 1.0.9274  winget\r\n",
            "1 upgrade available.\r\n",
            "1 package(s) have version numbers that cannot be determined. Use --include-unknown to see all results.\r\n",
        );
        let rows = tabela(output);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], ["Discord", "Discord.Discord", "1.0.9273", "1.0.9274", "winget"]);
    }

    #[test]
    fn upgrade_scan_distinguishes_empty_results_from_unavailable_results() {
        let empty = "No installed package found matching input criteria.";
        assert!(upgrade_scan_result(true, empty, "").unwrap().is_empty());
        assert!(upgrade_scan_result(true, "\r\n  ", "").is_none());
        assert!(upgrade_scan_result(false, empty, "").is_none());
        assert!(upgrade_scan_result(true, empty, "Failed to query source").is_none());
        assert!(upgrade_scan_result(true, &format!("Failed when searching source: winget\n{empty}"), "").is_none());
        assert!(upgrade_scan_result(true, "Unexpected command output", "").is_none());
    }

    #[test]
    fn upgrade_scan_includes_explicitly_targeted_updates_after_empty_message() {
        let output = concat!(
            "No installed package found matching input criteria.\r\n\r\n",
            "The following packages have an upgrade available, but require explicit targeting for upgrade:\r\n",
            "Name    Id              Version  Available Source\r\n",
            "-------------------------------------------------\r\n",
            "Discord Discord.Discord 1.0.9273 1.0.9274  winget\r\n",
        );
        let rows = upgrade_scan_result(true, output, "").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "Discord.Discord");
        assert_eq!(rows[0].disponivel, "1.0.9274");
    }

    #[test]
    fn installed_app_icon_is_discovered_when_display_icon_is_missing() {
        let location = std::env::temp_dir().join(format!("wacos-appstore-icon-test-{}", std::process::id()));
        std::fs::create_dir(&location).unwrap();
        let explicit = location.join("explicit, app.ico");
        let app_icon = location.join("app.ico");
        let exe = location.join("Fixture.exe");
        for file in [&explicit, &app_icon, &exe] {
            std::fs::File::create(file).unwrap();
        }
        let directory = location.to_str().unwrap();
        let spec = format!("\"{}\",0", explicit.display());
        assert_eq!(registered_icon(&spec, directory, "Fixture"), Some(explicit.clone()));
        assert_eq!(registered_icon("", directory, "Fixture"), Some(app_icon.clone()));
        std::fs::remove_file(&app_icon).unwrap();
        assert_eq!(registered_icon("", directory, "Fixture"), Some(exe.clone()));
        assert_eq!(registered_icon("", directory, "Another app"), None);
        std::fs::remove_file(explicit).unwrap();
        std::fs::remove_file(exe).unwrap();
        std::fs::remove_dir(location).unwrap();
    }
}

// ---- a fila de operações (uma por vez)
struct Op {
    id: String,
    fonte: String,
    acao: Acao,
    /// famílias de pacote do app (do catálogo), para desinstalar pelo Windows quando o winget não o acha
    pfn: Vec<String>,
}
static FILA: Mutex<VecDeque<Op>> = Mutex::new(VecDeque::new());
/// a vez do winget (operações e leitura do estado não rodam juntas)
static VEZ: Mutex<()> = Mutex::new(());
static CV: Condvar = Condvar::new();
static INICIADA: std::sync::Once = std::sync::Once::new();
static PENDING_CHANGES: AtomicUsize = AtomicUsize::new(0);

pub fn pedir(id: &str, fonte: &str, acao: Acao) {
    pedir_com_pfn(id, fonte, acao, Vec::new());
}
pub fn pedir_com_pfn(id: &str, fonte: &str, acao: Acao, pfn: Vec<String>) {
    INICIADA.call_once(|| {
        std::thread::spawn(|| loop {
            let op = {
                let mut q = FILA.lock().unwrap();
                while q.is_empty() {
                    q = CV.wait(q).unwrap();
                }
                q.pop_front().unwrap()
            };
            rodar(op);
            PENDING_CHANGES.fetch_sub(1, Ordering::AcqRel);
        });
    });
    let mut queue = FILA.lock().unwrap();
    queue.push_back(Op { id: id.into(), fonte: fonte.into(), acao, pfn });
    PENDING_CHANGES.fetch_add(1, Ordering::AcqRel);
    drop(queue);
    CV.notify_one();
}
pub fn changes_pending() -> bool {
    PENDING_CHANGES.load(Ordering::Acquire) != 0
}
/// ids na fila (esperando a vez)
pub fn na_fila() -> Vec<String> {
    FILA.lock().unwrap().iter().map(|o| o.id.clone()).collect()
}

/// "12.0 MB / 50.0 MB" ou "45%" num pedaço da saída
fn progresso(seg: &str) -> Option<f32> {
    if let Some(p) = seg.find('%') {
        let antes = &seg[..p];
        let n: String = antes.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
        if let Ok(v) = n.parse::<f32>() {
            return Some((v / 100.0).clamp(0.0, 1.0));
        }
    }
    let unid = |u: &str| match u {
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => 1.0,
    };
    if let Some((a, b)) = seg.split_once(" / ") {
        let pa: Vec<&str> = a.split_whitespace().collect();
        let pb: Vec<&str> = b.split_whitespace().collect();
        if pa.len() >= 2 && pb.len() >= 2 {
            let x = pa[pa.len() - 2].parse::<f64>().ok()? * unid(pa[pa.len() - 1]);
            let y = pb[0].parse::<f64>().ok()? * unid(pb[1]);
            if y > 0.0 {
                return Some((x / y).clamp(0.0, 1.0) as f32);
            }
        }
    }
    None
}

fn rodar(op: Op) {
    let mut args: Vec<&str> = match op.acao {
        Acao::Instalar => vec!["install"],
        Acao::Atualizar => vec!["upgrade"],
        Acao::Desinstalar => vec!["uninstall"],
    };
    args.extend(["--id", &op.id, "--exact", "--disable-interactivity", "--accept-source-agreements", "--silent"]);
    if op.acao != Acao::Desinstalar {
        args.push("--accept-package-agreements");
    }
    if !op.fonte.is_empty() {
        args.extend(["--source", &op.fonte]);
    }
    enviar(Resposta::Progresso { id: op.id.clone(), frac: -1.0, fase: String::new() });
    let mut ultimo = -2.0f32;
    let mut fase = String::new();
    let id = op.id.clone();
    // cada pedaço da saída (já sem as sequências do terminal)
    let mut tratar = |t: &str| {
        for seg in t.split(['\r', '\n']) {
            let s = seg.trim();
            if s.is_empty() {
                continue;
            }
            let l = s.to_lowercase();
            let nova = if l.starts_with("downloading") || l.starts_with("baixando") {
                "baixar"
            } else if l.contains("uninstall") || l.contains("desinstala") {
                "remover"
            } else if l.starts_with("starting package install") || l.starts_with("iniciando a instala") || l.starts_with("installing") || l.starts_with("instalando") {
                "instalar"
            } else {
                ""
            };
            if !nova.is_empty() && nova != fase {
                fase = nova.into();
                enviar(Resposta::Progresso { id: id.clone(), frac: -1.0, fase: fase.clone() });
                ultimo = -1.0;
            }
            if let Some(f) = progresso(s) {
                if (f - ultimo).abs() >= 0.01 {
                    ultimo = f;
                    enviar(Resposta::Progresso { id: id.clone(), frac: f, fase: fase.clone() });
                }
            }
        }
    };
    // com a saída num pipe o winget não desenha a barra de progresso: ele roda num pseudoconsole (ConPTY), como num
    // terminal, e a barra é lida dali; sem ConPTY, cai no pipe (só as fases)
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let is_uv_upgrade = op.acao == Acao::Atualizar
        && op.id.eq_ignore_ascii_case("astral-sh.uv")
        && op.fonte.eq_ignore_ascii_case("winget");
    let t0 = std::time::Instant::now();
    let mut r = unsafe { pty(&args, &mut tratar) };
    // falhou na hora sem dizer nada (visto uma vez logo depois de outra operação): tenta de novo uma vez
    if let Some((code, t)) = &r {
        if *code != 0 && !(is_uv_upgrade && *code == PORTABLE_INSTALL_FAILED)
            && t0.elapsed().as_secs() < 3 && !sem_vt(&String::from_utf8_lossy(t)).contains('[')
        {
            std::thread::sleep(std::time::Duration::from_millis(800));
            r = unsafe { pty(&args, &mut tratar) };
        }
    }
    let Some((mut code, mut output)) = r.or_else(|| run_piped(&args, &mut tratar)) else {
        enviar(Resposta::Fim { id: op.id, acao: op.acao, ok: false, msg: "winget".into() });
        return;
    };
    let mut log = format!("winget {}\n\n", args.join(" "));
    if is_uv_upgrade && code == PORTABLE_INSTALL_FAILED {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let mut retry_args = args.clone();
            retry_args.extend(["--scope", "user"]);
            let local = Path::new(&local);
            let package = local.join(r"Microsoft\WinGet\Packages").join(UV_PACKAGE);
            let result = retry_uv_upgrade(&package, &local.join("Temp"), || {
                unsafe { pty(&retry_args, &mut tratar) }
                    .or_else(|| run_piped(&retry_args, &mut tratar))
            });
            match result {
                Ok(Some((retry_code, retry_output))) => {
                    log.push_str(&sem_vt(&String::from_utf8_lossy(&output)));
                    log.push_str(&format!("\n\nRetry: winget {}\n\n", retry_args.join(" ")));
                    code = retry_code;
                    output = retry_output;
                }
                Err(error) => log.push_str(&format!("uv recovery: {error}\n\n")),
                Ok(None) => {}
            }
        }
    }
    let txt = sem_vt(&String::from_utf8_lossy(&output));
    // a última linha que diz algo (sem barras de progresso)
    let msg = txt
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('█') && !s.contains('▒') && s.chars().count() > 3)
        .last()
        .unwrap_or("")
        .to_string();
    log.push_str(&txt);
    let _ = fs::write(crate::loja::pasta().join("ultima-operacao.txt"), log.replace('\r', "\n"));
    // alguns apps da Store (o iCloud, por exemplo) estão instalados mas não aparecem no `winget list`, e o
    // `winget uninstall` responde 0x8A150014 (nenhum pacote encontrado): remove pela família de pacote, como o Windows
    if code != 0 && op.acao == Acao::Desinstalar && remover_pacote(&op.pfn) {
        enviar(Resposta::Fim { id: op.id, acao: op.acao, ok: true, msg: String::new() });
        return;
    }
    enviar(Resposta::Fim { id: op.id, acao: op.acao, ok: code == 0, msg });
}

fn run_piped(args: &[&str], progress: &mut dyn FnMut(&str)) -> Option<(u32, Vec<u8>)> {
    let mut child = winget(args)?;
    let mut stdout = child.stdout.take()?;
    let mut stderr = child.stderr.take()?;
    let stderr = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });
    let mut output = Vec::new();
    let mut buffer = [0u8; 4096];
    while let Ok(count) = stdout.read(&mut buffer) {
        if count == 0 {
            break;
        }
        let chunk = &buffer[..count];
        output.extend_from_slice(chunk);
        progress(&String::from_utf8_lossy(chunk));
    }
    let code = child.wait().ok().and_then(|status| status.code()).unwrap_or(1) as u32;
    output.extend(stderr.join().unwrap_or_default());
    if code != 0 {
        output.extend_from_slice(format!("\r\n(exit 0x{code:08X})\r\n").as_bytes());
    }
    Some((code, output))
}

fn retry_uv_upgrade(
    package: &Path,
    temp: &Path,
    retry: impl FnOnce() -> Option<(u32, Vec<u8>)>,
) -> io::Result<Option<(u32, Vec<u8>)>> {
    use comum::windows::Win32::Storage::FileSystem::{
        MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, MOVE_FILE_FLAGS,
    };

    let move_file = |source: &Path, target: &Path| {
        let source: Vec<_> = source.as_os_str().encode_wide().chain([0]).collect();
        let target: Vec<_> = target.as_os_str().encode_wide().chain([0]).collect();
        unsafe { MoveFileExW(PCWSTR(source.as_ptr()), PCWSTR(target.as_ptr()), MOVE_FILE_FLAGS(0)) }
            .map_err(io::Error::other)
    };
    for directory in [package, temp] {
        let metadata = fs::symlink_metadata(directory)?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "unexpected uv recovery directory"));
        }
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let backup = temp.join(format!("wacos-winget-uv-{}-{stamp}", std::process::id()));
    fs::create_dir(&backup)?;
    let mut moved = Vec::new();
    let result = (|| {
        for name in UV_EXECUTABLES {
            let original = package.join(name);
            let metadata = match fs::symlink_metadata(&original) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "unexpected uv executable path"));
            }
            move_file(&original, &backup.join(name))?;
            moved.push(name);
        }
        Ok(if moved.is_empty() { None } else { retry() })
    })();
    let updated = matches!(result, Ok(Some((0, _))));
    let mut restore_error = None;
    for name in moved {
        let saved = backup.join(name);
        if updated {
            let _ = fs::remove_file(saved);
        } else {
            let original = package.join(name);
            if let Err(error) = move_file(&saved, &original) {
                restore_error = Some(format!("{name}: {error}; backup: {}", backup.display()));
            }
        }
    }
    let _ = fs::remove_dir(&backup);
    if let Some(error) = restore_error {
        return Err(io::Error::other(error));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU32;

    struct TempPackage(PathBuf);

    impl TempPackage {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "wacos-uv-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempPackage {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn uv_upgrade_replaces_a_running_executable() {
        let temp = TempPackage::new();
        let package = temp.0.join("package");
        fs::create_dir(&package).unwrap();
        let uv = package.join("uv.exe");
        let ping = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\ping.exe");
        fs::copy(ping, &uv).unwrap();
        let mut running = Command::new(&uv)
            .args(["-t", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(SEM_JANELA)
            .spawn()
            .unwrap();
        let delete_was_blocked = fs::remove_file(&uv).is_err();
        let upgraded = retry_uv_upgrade(&package, &temp.0, || {
            fs::write(&uv, b"new uv").ok()?;
            Some((0, Vec::new()))
        });
        let kept_running = running.try_wait().unwrap().is_none();
        let _ = running.kill();
        let _ = running.wait();
        assert!(delete_was_blocked);
        assert!(kept_running);
        assert_eq!(upgraded.unwrap().unwrap().0, 0);
        assert_eq!(fs::read(uv).unwrap(), b"new uv");
    }

    #[test]
    fn uv_upgrade_failure_restores_missing_files_without_replacing_new_ones() {
        let temp = TempPackage::new();
        let package = temp.0.join("package");
        fs::create_dir(&package).unwrap();
        let uv = package.join("uv.exe");
        let uvx = package.join("uvx.exe");
        fs::write(&uv, b"old uv").unwrap();
        fs::write(&uvx, b"old uvx").unwrap();
        let failed = retry_uv_upgrade(&package, &temp.0, || {
            fs::write(&uv, b"new uv").unwrap();
            Some((1, Vec::new()))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(uv).unwrap(), b"new uv");
        assert_eq!(fs::read(uvx).unwrap(), b"old uvx");
    }
}

/// Remove-AppxPackage dos pacotes destas famílias que estiverem instalados; true se nenhum ficou
fn remover_pacote(pfn: &[String]) -> bool {
    let fams: Vec<String> = pfn.iter().map(|f| f.to_lowercase()).filter(|f| pacotes().contains(f)).collect();
    if fams.is_empty() || fams.iter().any(|f| !f.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')) {
        return false;
    }
    let lista = fams.iter().map(|f| format!("'{f}'")).collect::<Vec<_>>().join(",");
    let cmd = format!("Get-AppxPackage | Where-Object {{ @({lista}) -contains $_.PackageFamilyName.ToLower() }} | Remove-AppxPackage -ErrorAction Stop");
    let ok = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    ok && !fams.iter().any(|f| pacotes().contains(f))
}

/// tira as sequências de controle do terminal (ESC [ ... letra, ESC ] ... BEL) da saída do ConPTY
fn sem_vt(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('[') => {
                // parâmetros até a letra final; o "mover o cursor" vira quebra de linha (cada linha da tela é um pedaço)
                for d in it.by_ref() {
                    if ('@'..='~').contains(&d) {
                        if d == 'H' || d == 'G' || d == 'K' {
                            o.push('\n');
                        }
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(d) = it.next() {
                    if d == '\u{7}' || (d == '\u{1b}' && it.peek() == Some(&'\\')) {
                        if d == '\u{1b}' {
                            it.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    o
}

unsafe fn pty(args: &[&str], cada: &mut dyn FnMut(&str)) -> Option<(u32, Vec<u8>)> {
    use comum::windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use comum::windows::Win32::System::Console::*;
    use comum::windows::Win32::System::Pipes::CreatePipe;
    use comum::windows::Win32::System::Threading::*;
    let la = std::env::var("LOCALAPPDATA").ok()?;
    let exe = format!("{la}\\Microsoft\\WindowsApps\\winget.exe");
    let exe = if std::path::Path::new(&exe).exists() { exe } else { "winget.exe".to_string() };
    let mut cmd = format!("\"{exe}\"");
    for a in args {
        if a.contains(' ') {
            cmd.push_str(&format!(" \"{a}\""));
        } else {
            cmd.push(' ');
            cmd.push_str(a);
        }
    }
    let (mut in_r, mut in_w, mut out_r, mut out_w) = (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
    CreatePipe(&mut in_r, &mut in_w, None, 0).ok()?;
    CreatePipe(&mut out_r, &mut out_w, None, 0).ok()?;
    let fechar = |h: HANDLE| {
        let _ = CloseHandle(h);
    };
    let Ok(hpc) = CreatePseudoConsole(COORD { X: 160, Y: 40 }, in_r, out_w, 0) else {
        for h in [in_r, in_w, out_r, out_w] {
            fechar(h);
        }
        return None;
    };
    fechar(in_r);
    fechar(out_w);
    let mut tam = 0usize;
    let _ = InitializeProcThreadAttributeList(LPPROC_THREAD_ATTRIBUTE_LIST::default(), 1, 0, &mut tam);
    let mut mem = vec![0u8; tam.max(64)];
    let lista = LPPROC_THREAD_ATTRIBUTE_LIST(mem.as_mut_ptr() as *mut _);
    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    let mut pi = PROCESS_INFORMATION::default();
    let mut cw = comum::wz(&cmd);
    let criado = InitializeProcThreadAttributeList(lista, 1, 0, &mut tam).is_ok()
        && UpdateProcThreadAttribute(lista, 0, 0x0002_0016 /* PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE */, Some(hpc.0 as *const std::ffi::c_void), std::mem::size_of::<HPCON>(), None, None).is_ok()
        && {
            si.lpAttributeList = lista;
            CreateProcessW(None, PWSTR(cw.as_mut_ptr()), None, None, false, EXTENDED_STARTUPINFO_PRESENT, None, None, &si.StartupInfo, &mut pi).is_ok()
        };
    if !criado {
        ClosePseudoConsole(hpc);
        fechar(in_w);
        fechar(out_r);
        return None;
    }
    // lê numa thread (o ConPTY trava se ninguém esvaziar a saída)
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let leitor = out_r.0 as usize;
    let th = std::thread::spawn(move || {
        let h = HANDLE(leitor as *mut _);
        let mut b = [0u8; 8192];
        loop {
            let mut n = 0u32;
            if ReadFile(h, Some(&mut b), Some(&mut n), None).is_err() || n == 0 {
                break;
            }
            if tx.send(b[..n as usize].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut tudo = Vec::new();
    let mut resto = Vec::new();
    let entrega = |v: Vec<u8>, tudo: &mut Vec<u8>, resto: &mut Vec<u8>, cada: &mut dyn FnMut(&str)| {
        tudo.extend_from_slice(&v);
        // pode cortar um caractere UTF-8 no meio: o que sobra vai com o próximo pedaço
        resto.extend_from_slice(&v);
        let ate = match std::str::from_utf8(resto) {
            Ok(_) => resto.len(),
            Err(e) => e.valid_up_to(),
        };
        let t = String::from_utf8_lossy(&resto[..ate]).into_owned();
        resto.drain(..ate);
        // o console pergunta a posição do cursor (ESC[6n) e espera a resposta
        if t.contains("\u{1b}[6n") {
            let r = b"\x1b[1;1R";
            let _ = WriteFile(in_w, Some(r), None, None);
        }
        cada(&sem_vt(&t));
    };
    let start = std::time::Instant::now();
    let mut timed_out = false;
    loop {
        if start.elapsed() >= OP_TIMEOUT {
            timed_out = true;
            let _ = TerminateProcess(pi.hProcess, 1);
            break;
        }
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(v) => entrega(v, &mut tudo, &mut resto, cada),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(_) => {}
        }
        if WaitForSingleObject(pi.hProcess, 0) == WAIT_OBJECT_0 {
            break;
        }
    }
    let mut cod = 1u32;
    if !timed_out {
        let _ = GetExitCodeProcess(pi.hProcess, &mut cod);
    }
    // fechar o pseudoconsole solta o leitor (fim do arquivo); o que ainda estava no cano chega antes
    ClosePseudoConsole(hpc);
    while let Ok(v) = rx.recv_timeout(std::time::Duration::from_millis(500)) {
        entrega(v, &mut tudo, &mut resto, cada);
    }
    fechar(out_r);
    if th.is_finished() {
        let _ = th.join();
    }
    if timed_out {
        tudo = TIMEOUT_MSG.to_vec();
    }
    fechar(in_w);
    fechar(pi.hProcess);
    fechar(pi.hThread);
    DeleteProcThreadAttributeList(lista);
    if cod != 0 {
        tudo.extend_from_slice(format!("\r\n(exit 0x{cod:08X})\r\n").as_bytes());
    }
    Some((cod, tudo))
}

// ---- Abrir: o app no shell:AppsFolder (pela família do pacote ou pelo nome)
pub fn abrir(id: String, pfn: Vec<String>, titulo: String) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut alvo: Option<String> = None;
        let r = (|| -> Result<()> {
            let pasta: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let en: IEnumShellItems = pasta.BindToHandler(None, &BHID_EnumItems)?;
            let tl = titulo.to_lowercase();
            let mut parecido: Option<String> = None;
            loop {
                let mut it = [None];
                let mut n = 0u32;
                if en.Next(&mut it, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(it) = it[0].take() else { break };
                let pn = it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?;
                let parse = comum::from_pcwstr(PCWSTR(pn.0));
                CoTaskMemFree(Some(pn.0 as *const _));
                if pfn.iter().any(|f| parse.to_lowercase().starts_with(&format!("{}!", f.to_lowercase()))) {
                    alvo = Some(parse);
                    break;
                }
                if let Ok(dn) = it.GetDisplayName(SIGDN_NORMALDISPLAY) {
                    let nome = comum::from_pcwstr(PCWSTR(dn.0)).to_lowercase();
                    CoTaskMemFree(Some(dn.0 as *const _));
                    if nome == tl {
                        alvo = Some(parse.clone());
                    } else if parecido.is_none() && tl.len() >= 4 && (nome.starts_with(&tl) || tl.starts_with(&nome)) && nome.len() >= 4 {
                        parecido = Some(parse);
                    }
                }
            }
            if alvo.is_none() {
                alvo = parecido;
            }
            Ok(())
        })();
        let _ = r;
        let ok = alvo.map(|a| comum::shell_open(&format!("shell:AppsFolder\\{a}"), None)).unwrap_or(false);
        enviar(Resposta::Aberto { id, ok });
        CoUninitialize();
    });
}
