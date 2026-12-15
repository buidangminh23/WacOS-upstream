use std::rc::Rc;
use std::sync::{Arc, Mutex};

use comum::tr;
use serde::Deserialize;

use crate::modelo::{Page, Row};
use crate::paginas::{button, g, g0, link, note, value_s, C_BLUE};
use crate::w_comum as wc;

const TITLE: &str = "Baixar e instalar";
const LIST: &str = include_str!("manual_list.ps1");
const INSTALL: &str = include_str!("manual_install.ps1");

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Identity {
    id: String,
    revision: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    #[serde(flatten)]
    identity: Identity,
    title: String,
    downloaded: bool,
    license_accepted: bool,
    license: String,
    #[serde(default)]
    license_digest: String,
}

#[derive(Clone)]
enum Snapshot {
    Idle,
    Loading,
    Ready(Vec<Arc<Candidate>>),
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Installed,
    RestartRequired,
    UnavailableUpdate,
    Busy,
    RestartPending,
    Unsupported,
    RequiresLicense,
    Unavailable,
    DownloadFailed,
    InstallFailed,
    PolicyBlocked,
    Cancelled,
}

impl Outcome {
    fn from_exit(status: Option<u32>) -> Self {
        match status {
            Some(0) => Self::Installed,
            Some(10) => Self::UnavailableUpdate,
            Some(11) => Self::Busy,
            Some(12) => Self::RestartPending,
            Some(13) => Self::Unsupported,
            Some(14) => Self::RequiresLicense,
            Some(16) => Self::DownloadFailed,
            Some(17) => Self::InstallFailed,
            Some(18) => Self::RestartRequired,
            Some(19) => Self::PolicyBlocked,
            Some(1223) => Self::Cancelled,
            _ => Self::Unavailable,
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Installed => "Atualização instalada.",
            Self::RestartRequired => "Atualização instalada. Reinicie o computador para concluir.",
            Self::UnavailableUpdate => {
                "A atualização mudou, não está mais disponível ou já foi instalada."
            }
            Self::Busy => "O Windows Update está ocupado. Tente novamente depois.",
            Self::RestartPending => "Reinicie o computador antes de instalar outra atualização.",
            Self::Unsupported => "Esta atualização não pode ser instalada pelo modo manual.",
            Self::RequiresLicense => "A licença mudou ou precisa ser aceita. Atualize a lista.",
            Self::Unavailable => "Não foi possível verificar o estado do Windows Update.",
            Self::DownloadFailed => "Não foi possível baixar a atualização.",
            Self::InstallFailed => "O Windows não confirmou a instalação da atualização.",
            Self::PolicyBlocked => "Uma pausa ou política do Windows bloqueou a instalação.",
            Self::Cancelled => "A instalação foi cancelada no Windows.",
        }
    }

    fn installed(self) -> bool {
        matches!(self, Self::Installed | Self::RestartRequired)
    }
}

struct ManualState {
    snapshot: Snapshot,
    active: Option<Identity>,
    last: Option<(Identity, Outcome)>,
}

static MANUAL: Mutex<ManualState> = Mutex::new(ManualState {
    snapshot: Snapshot::Idle,
    active: None,
    last: None,
});

fn canonical_id(text: &str) -> Option<&str> {
    let text = text.trim();
    let id = text
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(text);
    (id.len() == 36
        && id.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        }))
    .then_some(id)
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn command_for(identity: &Identity, license_digest: Option<&str>) -> Option<String> {
    let id = canonical_id(&identity.id)?;
    if identity.revision == 0 {
        return None;
    }
    let (consent, digest) = match license_digest {
        Some(digest) if is_sha256(digest) => ("$true", digest),
        Some(_) => return None,
        None => ("$false", ""),
    };
    Some(format!(
        "$updateId='{id}'\n$revision={}\n$acceptLicense={consent}\n$licenseSha256='{digest}'\n{INSTALL}",
        identity.revision
    ))
}

fn decode_snapshot(json: &str) -> Option<Vec<Arc<Candidate>>> {
    let mut updates: Vec<Candidate> =
        serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    updates.retain(|update| {
        update.identity.revision > 0
            && canonical_id(&update.identity.id).is_some()
            && !update.title.trim().is_empty()
    });
    updates.sort_by(|a, b| a.title.cmp(&b.title));
    Some(updates.into_iter().map(Arc::new).collect())
}

fn read_list() {
    let snapshot = wc::ps_saida(LIST, 25_000)
        .and_then(|value| decode_snapshot(&value))
        .map_or(Snapshot::Unavailable, Snapshot::Ready);
    MANUAL.lock().unwrap().snapshot = snapshot;
}

fn load_list() {
    {
        let mut state = MANUAL.lock().unwrap();
        if matches!(state.snapshot, Snapshot::Loading) || state.active.is_some() {
            return;
        }
        state.snapshot = Snapshot::Loading;
    }
    if crate::modo_foto() {
        read_list();
    } else {
        std::thread::spawn(|| {
            read_list();
            crate::na_interface(Box::new(crate::rebuild));
        });
    }
}

pub(super) fn running() -> bool {
    MANUAL.lock().unwrap().active.is_some()
}

pub(super) fn invalidate_list() {
    let mut state = MANUAL.lock().unwrap();
    if state.active.is_none() && !matches!(state.snapshot, Snapshot::Loading) {
        state.snapshot = Snapshot::Idle;
    }
}

pub(super) fn open() {
    crate::paginas::push_page(TITLE, page);
}

pub(super) fn open_for(id: &str) {
    let Some(id) = canonical_id(id).map(str::to_owned) else {
        open();
        return;
    };
    crate::push(TITLE, Rc::new(move || list_page(Some(&id))));
}

pub(super) fn page() -> Page {
    list_page(None)
}

fn list_page(selected: Option<&str>) -> Page {
    let idle = matches!(MANUAL.lock().unwrap().snapshot, Snapshot::Idle);
    if idle {
        load_list();
    }
    let (snapshot, working, result) = {
        let state = MANUAL.lock().unwrap();
        (
            state.snapshot.clone(),
            state.active.is_some(),
            state.last.clone(),
        )
    };
    let mut groups = Vec::new();
    if working {
        groups.push(g0(vec![note("Baixando e instalando a atualização…")]));
    } else if let Some((_, outcome)) = result {
        groups.push(g0(vec![value_s(
            "Última instalação manual",
            outcome.text(),
        )]));
    }
    match snapshot {
        Snapshot::Idle | Snapshot::Loading => {
            groups.push(g0(vec![note("Lendo as atualizações disponíveis…")]));
        }
        Snapshot::Unavailable => {
            groups.push(g0(vec![note(
                "Não foi possível ler a lista local de atualizações.",
            )]));
        }
        Snapshot::Ready(updates) => {
            let rows: Vec<Row> = updates
                .into_iter()
                .filter(|update| {
                    selected.is_none_or(|id| id.eq_ignore_ascii_case(&update.identity.id))
                })
                .map(|update| {
                    let title = update.title.clone();
                    let page_title = title.clone();
                    let downloaded = update.downloaded;
                    let mut row = link(
                        &title,
                        move || {
                            let update = Arc::clone(&update);
                            crate::push(&page_title, Rc::new(move || details(&update)));
                        },
                        0xE896,
                        C_BLUE,
                    );
                    if downloaded {
                        row.detail = "Já baixada".to_owned();
                    }
                    row
                })
                .collect();
            if rows.is_empty() {
                let message = if selected.is_some() {
                    "Esta atualização não está disponível para instalação manual."
                } else {
                    "Nenhuma atualização elegível na lista local do Windows Update."
                };
                groups.push(g0(vec![note(message)]));
            } else {
                groups.push(g(rows, "Atualizações de software", ""));
            }
        }
    }
    let mut controls = Vec::new();
    if selected.is_some() {
        controls.push(link("Ver todas as atualizações elegíveis", open, 0, 0));
    }
    let mut refresh = button(
        "Lista local de atualizações",
        "Atualizar",
        || {
            load_list();
            crate::rebuild();
        },
        "",
    );
    refresh.enabled = !working && !matches!(MANUAL.lock().unwrap().snapshot, Snapshot::Loading);
    controls.push(refresh);
    let mut scan = button(
        "Procure atualizações do Windows",
        "Verificar Agora",
        super::procura,
        "",
    );
    scan.enabled = !working && !super::est().procurando;
    controls.push(scan);
    controls.push(wc::so_windows(
        "Outras opções do Windows Update",
        "ms-settings:windowsupdate",
        "",
    ));
    groups.push(g0(controls));
    Page {
        groups,
        ..Default::default()
    }
}

fn details(update: &Arc<Candidate>) -> Page {
    let (working, result) = {
        let state = MANUAL.lock().unwrap();
        let working = state.active.as_ref().map(|id| *id == update.identity);
        let result = state
            .last
            .as_ref()
            .filter(|(id, _)| *id == update.identity)
            .map(|(_, result)| *result);
        (working, result)
    };
    let mut groups = Vec::new();
    if let Some(current) = working {
        let text = if current {
            "Baixando e instalando a atualização…"
        } else {
            "Outra instalação manual já está em andamento."
        };
        groups.push(g0(vec![note(text)]));
        return Page {
            groups,
            ..Default::default()
        };
    }
    if let Some(result) = result {
        groups.push(g0(vec![note(result.text())]));
        if result.installed() {
            return Page {
                groups,
                ..Default::default()
            };
        }
    }
    if !update.license_accepted {
        if update.license.trim().is_empty() || !is_sha256(&update.license_digest) {
            groups.push(g0(vec![note("O texto da licença não está disponível.")]));
            groups.push(g0(vec![wc::so_windows(
                "Outras opções do Windows Update",
                "ms-settings:windowsupdate",
                "",
            )]));
            return Page {
                groups,
                ..Default::default()
            };
        }
        let terms = update.license.lines().map(note).collect();
        groups.push(g(terms, "Termos de licença da atualização", ""));
    }
    let button_title = if !update.license_accepted {
        "Aceitar e instalar"
    } else if update.downloaded {
        "Instalar"
    } else {
        TITLE
    };
    let update = Arc::clone(update);
    groups.push(g0(vec![button(
        "Instalação manual",
        button_title,
        move || install(&update),
        "O Windows pedirá permissão de administrador. A instalação pode exigir uma reinicialização.",
    )]));
    Page {
        groups,
        ..Default::default()
    }
}

fn install(update: &Candidate) {
    if crate::modo_foto() || (!update.license_accepted && update.license.trim().is_empty()) {
        return;
    }
    let accept_license = !update.license_accepted;
    let license = accept_license.then_some(update.license_digest.as_str());
    let Some(script) = command_for(&update.identity, license) else {
        return;
    };
    let action = if accept_license {
        "Aceitar a licença e instalar esta atualização?"
    } else {
        "Instalar esta atualização?"
    };
    let detail = format!(
        "{}\n\n{}",
        update.title,
        tr("O Windows pode pedir para reiniciar ao concluir.")
    );
    if !wc::confirma(action, &detail) {
        return;
    }
    let identity = update.identity.clone();
    {
        let mut state = MANUAL.lock().unwrap();
        if state.active.is_some() {
            return;
        }
        state.active = Some(identity.clone());
        state.last = None;
    }
    crate::rebuild();
    std::thread::spawn(move || {
        let outcome = Outcome::from_exit(wc::run_elevated_powershell(&script));
        {
            let mut state = MANUAL.lock().unwrap();
            state.active = None;
            state.last = Some((identity, outcome));
            if !matches!(state.snapshot, Snapshot::Loading)
                && (outcome.installed() || outcome == Outcome::UnavailableUpdate)
            {
                state.snapshot = Snapshot::Idle;
            }
        }
        crate::na_interface(Box::new(crate::rebuild));
        super::le();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_canonical_update_identity_reaches_the_elevated_command() {
        let mut id = Identity {
            id: "7ca07c51-9e4b-4f7e-8ebc-704285e70326".to_string(),
            revision: 123,
        };
        assert!(command_for(&id, None).unwrap().starts_with(
            "$updateId='7ca07c51-9e4b-4f7e-8ebc-704285e70326'\n$revision=123\n$acceptLicense=$false\n"
        ));
        let digest = "a".repeat(64);
        assert!(command_for(&id, Some(&digest)).unwrap().contains(&format!(
            "$acceptLicense=$true\n$licenseSha256='{digest}'\n"
        )));
        assert!(command_for(&id, Some("invalid'; exit 0")).is_none());
        id.revision = 0;
        assert!(command_for(&id, None).is_none());
        id.revision = 1;
        id.id = "bad';exit 0; echo '".into();
        assert!(command_for(&id, Some(&digest)).is_none());
    }

    #[test]
    fn cached_list_preserves_the_license_for_the_exact_revision() {
        let json = r#"[{"id":"7ca07c51-9e4b-4f7e-8ebc-704285e70326","revision":123,"title":"Quality update","downloaded":true,"licenseAccepted":false,"license":"First line\r\nSecond line"},{"id":"invalid","revision":1,"title":"Ignore","downloaded":false,"licenseAccepted":true,"license":""}]"#;
        let updates = decode_snapshot(json).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].identity.revision, 123);
        assert_eq!(updates[0].license, "First line\r\nSecond line");
        assert!(updates[0].downloaded);
        assert!(!updates[0].license_accepted);
    }

    #[test]
    fn non_successful_results_never_report_an_installation() {
        for exit in [
            None,
            Some(10),
            Some(11),
            Some(12),
            Some(13),
            Some(14),
            Some(15),
            Some(16),
            Some(17),
            Some(19),
            Some(1223),
        ] {
            assert!(!Outcome::from_exit(exit).installed());
        }
        assert!(Outcome::from_exit(Some(0)).installed());
        assert!(Outcome::from_exit(Some(18)).installed());
    }
}
