#![allow(dead_code)]

use std::sync::Mutex;

use comum::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use comum::*;

use crate::modelo::*;
use crate::paginas::*;
use crate::rebuild;
use crate::w_comum as wc;

mod manual;
mod orchestrator;
pub use manual::OPTIONAL_TITLE;
use orchestrator::{ScanResult, Update};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ScanFeedback {
    #[default]
    Idle,
    Complete,
    Partial,
    Unfinished,
    Failed,
}

#[derive(Clone, Default)]
struct Estado {
    ultima_busca: String,
    ultima_instalacao: String,
    reiniciar: bool,
    historico: Vec<(String, i32, String)>,
    pendentes: Option<Vec<Update>>,
    lendo: bool,
    loaded: bool,
    procurando: bool,
    scan_feedback: ScanFeedback,
    orchestrator_scanning: bool,
    orchestrator_working: bool,
}
static E: Mutex<Option<Estado>> = Mutex::new(None);
fn est() -> Estado {
    E.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}
fn muda(f: impl FnOnce(&mut Estado)) {
    let mut g = E.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Estado::default));
}

const LER: &str = r#"
$s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher()
$a=New-Object -ComObject Microsoft.Update.AutoUpdate
try { 'L'+[char]9+$a.Results.LastSearchSuccessDate.ToLocalTime().ToString('yyyy-MM-dd HH:mm') } catch {}
try { 'I'+[char]9+$a.Results.LastInstallationSuccessDate.ToLocalTime().ToString('yyyy-MM-dd HH:mm') } catch {}
try { 'R'+[char]9+(New-Object -ComObject Microsoft.Update.SystemInfo).RebootRequired } catch {}
$n=$q.GetTotalHistoryCount(); if($n -gt 0){ $q.QueryHistory(0,[Math]::Min(80,$n)) | Where-Object { $_.Title -and $_.Title -notmatch '^[0-9A-Z]{12}-' } | ForEach-Object { 'H'+[char]9+$_.Date.ToLocalTime().ToString('yyyy-MM-dd')+[char]9+$_.ResultCode+[char]9+$_.Title } }
"#;
const PROCURAR: &str = r#"
$ErrorActionPreference='Stop'
$s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher()
$r=$q.Search("IsInstalled=0 and IsHidden=0 and Type='Software'"); 'S'+[char]9+[int]$r.ResultCode
foreach($u in $r.Updates){ 'P'+[char]9+$u.Identity.UpdateID+[char]9+$u.Title }
"#;

fn le() {
    let mut current = E.lock().unwrap_or_else(|error| error.into_inner());
    let state = current.get_or_insert_with(Estado::default);
    if state.lendo {
        return;
    }
    state.lendo = true;
    drop(current);
    std::thread::spawn(le_agora);
}
/// os apps da Store também entram no histórico do Windows Update: ficam de fora (o título começa pelo id do pacote)
fn le_agora() {
    {
        let managed = orchestrator::snapshot();
        let out = wc::ps_saida(LER, 60000).unwrap_or_default();
        let mut n = Estado::default();
        for l in out.lines() {
            let c: Vec<&str> = l.splitn(4, '\t').collect();
            match c.first().copied() {
                Some("L") if c.len() > 1 => n.ultima_busca = c[1].to_string(),
                Some("I") if c.len() > 1 => n.ultima_instalacao = c[1].to_string(),
                Some("R") if c.len() > 1 => n.reiniciar = c[1].trim().eq_ignore_ascii_case("true"),
                Some("H") if c.len() > 3 && n.historico.len() < 30 && !n.historico.iter().any(|h| h.2 == c[3]) => n.historico.push((c[1].to_string(), c[2].trim().parse().unwrap_or(0), c[3].to_string())),
                _ => {}
            }
        }
        muda(|e| {
            e.ultima_busca = n.ultima_busca;
            e.ultima_instalacao = n.ultima_instalacao;
            e.reiniciar = n.reiniciar;
            e.historico = n.historico;
            e.loaded = true;
            e.lendo = false;
            if let Some(managed) = managed {
                e.orchestrator_scanning = managed.scanning;
                e.orchestrator_working = managed.working;
                if !e.procurando && (!managed.updates.is_empty() || e.pendentes.is_some()) {
                    e.pendentes = Some(managed.updates);
                }
            }
        });
        crate::na_interface(Box::new(rebuild));
    }
}
fn fallback_scan() -> ScanResult {
    let output = wc::ps_saida(PROCURAR, 180_000).unwrap_or_default();
    let partial = match output.lines().find_map(|line| line.strip_prefix("S\t")) {
        Some("2") => false,
        Some("3") => true,
        _ => return ScanResult::Failed,
    };
    let updates = output.lines().filter_map(|line| {
        let (id, title) = line.strip_prefix("P\t")?.split_once('\t')?;
        Some(Update { id: id.into(), title: title.into(), action: String::new() })
    }).collect();
    ScanResult::Complete(updates, partial)
}

fn procura() {
    if crate::modo_foto() || manual::running() || manual::scanning() {
        return;
    }
    let mut current = E.lock().unwrap_or_else(|error| error.into_inner());
    let state = current.get_or_insert_with(Estado::default);
    if state.procurando {
        return;
    }
    state.procurando = true;
    state.scan_feedback = ScanFeedback::Idle;
    drop(current);
    rebuild();
    std::thread::spawn(|| {
        let result = match orchestrator::scan_now() {
            ScanResult::Unavailable => fallback_scan(),
            result => result,
        };
        muda(|state| {
            state.procurando = false;
            state.scan_feedback = match result {
                ScanResult::Complete(updates, partial) => {
                    state.pendentes = Some(updates);
                    if partial { ScanFeedback::Partial } else { ScanFeedback::Complete }
                }
                ScanResult::Unfinished => ScanFeedback::Unfinished,
                _ => ScanFeedback::Failed,
            };
        });
        manual::invalidate_list();
        crate::na_interface(Box::new(rebuild));
        le();
    });
}

const UX: &str = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";

fn pausado_ate() -> Option<String> {
    let v = wc::sz(HKEY_LOCAL_MACHINE, UX, "PauseUpdatesExpiryTime")?;
    // "2026-12-12T10:00:00Z": só a data; já passou = não pausado
    let d = v.get(..10)?.to_string();
    let st = unsafe { comum::windows::Win32::System::SystemInformation::GetLocalTime() };
    let hoje = format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay);
    if d.as_str() < hoje.as_str() {
        None
    } else {
        Some(format!("{}/{}/{}", &d[8..10], &d[5..7], &d[..4]))
    }
}
pub fn historico() -> Page {
    let mut p = Page::default();
    let e = est();
    let mut gr = g0(vec![]);
    for (data, res, titulo) in e.historico.iter() {
        let estado = match res {
            2 => tr("Instalada"),
            3 => tr("Instalada com erros"),
            4 | 5 => tr("Falhou"),
            1 => tr("Em andamento"),
            _ => String::new(),
        };
        let mut r = value_s(titulo, &estado);
        r.detail = data.clone();
        r.literal_value = true;
        gr.rows.push(r);
    }
    if gr.rows.is_empty() {
        gr.rows.push(note("Nenhuma atualização no histórico."));
    }
    p.groups.push(gr);
    p.groups.push(g0(vec![wc::so_windows("Desinstalar atualizações", "ms-settings:windowsupdate-history", "")]));
    p
}

pub fn manual_page() -> Page {
    manual::page()
}

pub fn optional_page() -> Page {
    manual::optional_page()
}

pub fn pagina() -> Page {
    let mut p = Page::default();
    let e = est();
    if !e.loaded && !e.lendo {
        if crate::modo_foto() {
            muda(|e| e.lendo = true);
            le_agora();
            return pagina();
        }
        le();
    }
    let installing = manual::running();
    let scanning = manual::scanning();
    let status = if installing {
        tr("Baixando e instalando a atualização…")
    } else if scanning || e.procurando || e.orchestrator_scanning {
        tr("Procurando atualizações…")
    } else if e.reiniciar {
        tr("Reinicie o computador para terminar de instalar as atualizações.")
    } else if e.orchestrator_working {
        tr("O Windows está baixando ou instalando atualizações.")
    } else if e.scan_feedback == ScanFeedback::Failed {
        tr("A verificação de atualizações falhou.")
    } else if e.scan_feedback == ScanFeedback::Partial {
        tr("A verificação de atualizações terminou com resultados parciais.")
    } else if e.scan_feedback == ScanFeedback::Unfinished {
        tr("A verificação de atualizações ainda não terminou.")
    } else {
        match &e.pendentes {
            Some(l) if l.is_empty() => tr("O Windows está atualizado."),
            Some(l) => cf!(tr("%d atualizações disponíveis"), l.len() as i32),
            None => tr("Procure atualizações do Windows"),
        }
    };
    let busca = if e.ultima_busca.is_empty() { String::new() } else { format!("{} {}", tr("Última verificação:"), e.ultima_busca) };
    p.groups.push(plain(hero(0xE895, C_GRAY, "Windows Update", "")));
    let mut topo = vec![button(&status, if e.procurando { "Procurando…" } else { "Verificar Agora" }, procura, &busca)];
    topo[0].literal_value = true;
    topo[0].enabled = !installing && !scanning && !e.procurando;
    topo.push(button("Atualizar estado", "Atualizar", le, ""));
    if let Some(updates) = &e.pendentes {
        for update in updates {
            let update = update.clone();
            let title = update.title.clone();
            let button_title = title.clone();
            topo.push(link(&title, move || {
                let update = update.clone();
                crate::push(&button_title, std::rc::Rc::new(move || update_details(&update)));
            }, 0xE896, C_BLUE));
        }
    }
    topo.push(button("Baixar e instalar", "Selecionar", manual::open, ""));
    topo.push(link(OPTIONAL_TITLE, manual::open_optional, 0xE896, C_BLUE));
    if e.reiniciar {
        topo.push(wc::so_windows("Reiniciar agora", "ms-settings:windowsupdate-restartoptions", "Escolha quando reiniciar"));
    }
    p.groups.push(g0(topo));
    let mut pausa_rows = vec![wc::so_windows("Pausar ou retomar atualizações", "ms-settings:windowsupdate", "")];
    if let Some(until) = pausado_ate() {
        pausa_rows.push(value_s("Pausado até", &until));
    }
    if let (Some(a), Some(b)) = (wc::dword(HKEY_LOCAL_MACHINE, UX, "ActiveHoursStart"), wc::dword(HKEY_LOCAL_MACHINE, UX, "ActiveHoursEnd")) {
        pausa_rows.push(value_s("Horário ativo", &format!("{a:02}:00 – {b:02}:00")));
    }
    p.groups.push(g0(pausa_rows));
    let n = e.historico.len();
    p.groups.push(g0(vec![
        link_v("Histórico de Atualizações", || crate::paginas::push_page("Histórico de Atualizações", historico), 0xE81C, C_GRAY, move || if n > 0 { n.to_string() } else { String::new() }),
        wc::so_windows("Opções Avançadas", "ms-settings:windowsupdate-options", ""),
        wc::so_windows("Programa Windows Insider", "ms-settings:windowsinsider", ""),
    ]));
    if !e.ultima_instalacao.is_empty() {
        p.groups.push(g0(vec![value_s("Última instalação", &e.ultima_instalacao)]));
    }
    p
}

fn update_details(update: &Update) -> Page {
    let mut rows = Vec::new();
    if !update.id.is_empty() {
        let mut row = value_s("Identificador da atualização", &update.id);
        row.literal_value = true;
        rows.push(row);
    }
    if !update.action.is_empty() {
        let mut row = value_s("Ação atual", &update.action);
        row.literal_value = true;
        rows.push(row);
    }
    let id = update.id.clone();
    rows.push(button("Baixar e instalar", "Selecionar", move || manual::open_for(&id), ""));
    Page { groups: vec![g0(rows)], ..Default::default() }
}
