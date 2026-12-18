//! O Claude na Ilha (ajuste `ilha_claude`, desligado por padrão): mostra quando o Claude Code (o `claude` do terminal ou o
//! app Claude para desktop) está trabalhando e quanto foi usado. Só lê arquivos locais, nada vai para a internet:
//!   - `%USERPROFILE%\.claude\sessions\<pid>.json`: o próprio Claude Code escreve `status` ("busy"/"idle"), o nome da
//!     sessão e a pasta; com o processo vivo e "busy", a sessão está trabalhando
//!   - `%USERPROFILE%\.claude\projects\<projeto>\<sessão>.jsonl` (e `<sessão>\subagents\*.jsonl`): as mensagens do
//!     assistente trazem `usage` (tokens de entrada, saída e cache). Lidas aos pedaços, do último ponto lido até o fim
//!     (nunca o arquivo inteiro de novo); a mesma mensagem aparece em várias linhas (uma por bloco), conta uma vez pelo id
//! A janela de 5 horas é a mesma conta do ccusage: começa na hora cheia da primeira mensagem e dura 5 h (ou até 5 h sem
//! nada). O custo é só uma estimativa pelo preço da API (o plano Pro/Max cobra outra coisa); a porcentagem do limite do
//! plano não aparece: o Claude Code não grava o limite em lugar nenhum.
//! O Claude que a própria Siri/Ilha abre (pasta WacOS-Siri, `siri_claude_aberto.rs`) não acende o "trabalhando".
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use comum::windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
use comum::windows::Win32::System::SystemInformation::GetLocalTime;
use comum::windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// tokens somados (e o custo estimado em dólares, pelo preço da API)
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Uso {
    pub entrada: u64,
    pub saida: u64,
    pub cache_w: u64,
    pub cache_r: u64,
    pub custo: f64,
    /// alguma mensagem de um modelo sem preço conhecido (o custo fica por baixo)
    pub sem_preco: bool,
}
impl Uso {
    pub fn total(&self) -> u64 {
        self.entrada + self.saida + self.cache_w + self.cache_r
    }
    fn soma(&mut self, e: &Evento) {
        self.entrada += e.entrada;
        self.saida += e.saida;
        self.cache_w += e.cache_w;
        self.cache_r += e.cache_r;
        match preco(&e.modelo) {
            Some((pin, pout, pcr)) => self.custo += (e.entrada as f64 * pin + e.cache_w as f64 * pin * 1.25 + e.cache_r as f64 * pcr + e.saida as f64 * pout) / 1e6,
            None => self.sem_preco = true,
        }
    }
}

/// o que a Ilha desenha
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Estado {
    /// alguma sessão trabalhando agora
    pub ativo: bool,
    /// quantas sessões trabalhando
    pub n_ativos: usize,
    /// o nome da sessão (o título que o Claude Code dá) e a pasta (só o último nome) da que trabalha, ou da última usada
    pub nome: String,
    pub projeto: String,
    /// desde quando (ms, relógio Unix) a sessão está trabalhando
    pub desde_ms: i64,
    pub sessao: Uso,
    pub janela: Uso,
    /// quando a janela de 5 h atual acaba (ms, Unix); 0 = nenhuma aberta
    pub janela_fim_ms: i64,
    pub hoje: Uso,
    /// já leu as conversas ao menos uma vez
    pub pronto: bool,
    /// o limite de verdade da janela de 5 h do plano, quando há uma leitura recente (ver `limite_5h`)
    pub limite_5h: Option<Limite>,
    pub vivas: Vec<Viva>,
    pub claude_ativos: usize,
    pub codex_ativos: usize,
    pub fim: Option<Viva>,
    pub fim_seq: u64,
    pub prompt_ms: [i64; 2],
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Viva {
    pub id: String,
    pub codex: bool,
    pub nome: String,
    pub projeto: String,
    pub desde_ms: i64,
    pub activity: Activity,
    pub activity_ms: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    Starting,
    Thinking,
    Reading,
    Editing,
    Running,
    Asking,
    Approval,
    Responding,
    #[default]
    Working,
}

impl Activity {
    fn tool(name: &str) -> Self {
        match name.rsplit("__").next().unwrap_or(name) {
            "AskUserQuestion" | "request_user_input" | "request_user_input_async" => Self::Asking,
            "ExitPlanMode" | "request_permissions" => Self::Approval,
            "Read" | "Grep" | "Glob" | "WebSearch" | "WebFetch" | "read_file" | "view_image" | "web_search" | "list_directory" => Self::Reading,
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch" | "edit_file" | "write_file" => Self::Editing,
            "Bash" | "PowerShell" | "exec" | "exec_command" | "write_stdin" | "shell" | "shell_command" | "wait" => Self::Running,
            _ => Self::Working,
        }
    }

    fn waiting(self) -> bool {
        matches!(self, Self::Asking | Self::Approval)
    }
}

#[derive(Default)]
struct ActivityTrace {
    activity: Activity,
    changed: i64,
    last: i64,
    async_question: bool,
    tool_done: i64,
}

impl ActivityTrace {
    fn mark(&mut self, activity: Activity, at: i64) {
        if self.async_question || at < self.last {
            return;
        }
        if self.activity != activity || self.changed == 0 || (self.tool_done > 0 && at >= self.tool_done + 1600) {
            self.activity = activity;
            self.changed = at;
        }
        self.last = at;
        self.tool_done = 0;
    }

    fn returned(&mut self, at: i64) {
        if !self.async_question && at >= self.last {
            if self.activity.waiting() {
                self.mark(Activity::Thinking, at);
            } else {
                self.last = at;
                self.tool_done = at;
            }
        }
    }

    fn visible(&self, start: i64, now: i64) -> (Activity, i64) {
        if self.activity.waiting() && self.last >= start {
            return (self.activity, self.changed.max(start));
        }
        if now - start < 2500 {
            return (Activity::Starting, start);
        }
        if self.last < start || self.activity == Activity::Starting {
            return (Activity::Thinking, start + 2500);
        }
        if self.tool_done > 0 && now >= self.tool_done + 1600 {
            return (Activity::Thinking, self.tool_done + 1600);
        }
        (self.activity, self.changed.max(start + 2500))
    }

    fn claude(&mut self, record: &serde_json::Value, at: i64) {
        if record["isSidechain"] == true {
            return;
        }
        match record["type"].as_str() {
            Some("call-started") => self.mark(Activity::tool(record["name"].as_str().unwrap_or("")), at),
            Some("assistant") => {
                let Some(blocks) = record["message"]["content"].as_array() else { return };
                for b in blocks {
                    match b["type"].as_str() {
                        Some("thinking" | "redacted_thinking") => self.mark(Activity::Thinking, at),
                        Some("text") => self.mark(Activity::Responding, at),
                        Some("tool_use") => self.mark(Activity::tool(b["name"].as_str().unwrap_or("")), at),
                        _ => {}
                    }
                }
            }
            Some("user") if record["message"]["content"][0]["type"] == "tool_result" => self.returned(at),
            Some("user") => self.mark(Activity::Thinking, at),
            _ => {}
        }
    }
}

fn claude_prompt(record: &serde_json::Value) -> bool {
    if record["type"] != "user" || record["isSidechain"] == true || record["isMeta"] == true
        || record["isCompactSummary"] == true || record["message"]["model"] == "<synthetic>"
        || record["cwd"].as_str().is_some_and(|p| p.to_ascii_lowercase().contains("wacos-siri"))
    {
        return false;
    }
    let text = |s: &str| {
        let s = s.trim();
        !s.is_empty() && !["<local-command-", "<task-notification>", "<system-reminder>", "[Request interrupted by user"]
            .iter().any(|prefix| s.starts_with(prefix))
    };
    let content = &record["message"]["content"];
    content.as_str().is_some_and(text) || content.as_array().is_some_and(|blocks| {
        !blocks.iter().any(|b| b["type"] == "tool_result")
            && blocks.iter().any(|b| b["type"] == "image" || (b["type"] == "text" && b["text"].as_str().is_some_and(text)))
    })
}

#[derive(Default)]
struct CodexSession {
    offset: u64,
    prompt_ms: i64,
    project: String,
    started: i64,
    completed: bool,
    ended: bool,
    child: bool,
    trace: ActivityTrace,
}

impl CodexSession {
    fn ingest(&mut self, record: &serde_json::Value, at: i64) {
        let p = &record["payload"];
        let kind = p["type"].as_str().unwrap_or("");
        let activity = match (record["type"].as_str(), kind) {
            (Some("event_msg"), "user_message") => {
                self.prompt_ms = self.prompt_ms.max(at);
                return;
            }
            (Some("event_msg"), "item_completed") if p["item"]["type"] == "UserMessage" => {
                self.prompt_ms = self.prompt_ms.max(at);
                return;
            }
            (Some("event_msg"), "task_started" | "turn_started") => {
                self.started = at;
                self.completed = false;
                self.ended = false;
                self.trace = ActivityTrace::default();
                Activity::Starting
            }
            (Some("event_msg"), "task_complete" | "turn_complete" | "turn_aborted" | "task_cancelled") => {
                self.completed = matches!(kind, "task_complete" | "turn_complete");
                self.ended = true;
                self.started = 0;
                self.trace = ActivityTrace::default();
                return;
            }
            _ if self.ended => return,
            (Some("event_msg"), "request_user_input") => Activity::Asking,
            (Some("event_msg"), "exec_approval_request" | "apply_patch_approval_request" | "request_permissions") => Activity::Approval,
            (Some("event_msg"), "agent_reasoning") | (Some("response_item"), "reasoning") => Activity::Thinking,
            (Some("event_msg"), "agent_message") | (Some("response_item"), "agent_message") => Activity::Responding,
            (Some("response_item"), "message") if p["role"] == "assistant" => Activity::Responding,
            (Some("response_item"), "message") if p["role"] == "user" => {
                self.trace.async_question = false;
                Activity::Thinking
            }
            (Some("response_item"), "function_call" | "custom_tool_call") => Activity::tool(p["name"].as_str().unwrap_or("")),
            (Some("response_item"), "web_search_call") => Activity::Reading,
            (Some("response_item"), "function_call_output" | "custom_tool_call_output") => {
                self.trace.returned(at);
                return;
            }
            _ => return,
        };
        if self.started == 0 {
            self.started = at;
            self.completed = false;
        }
        self.trace.mark(activity, at);
        if activity == Activity::Asking && p["name"] == "request_user_input_async" {
            self.trace.async_question = true;
        }
    }

    fn read(&mut self, path: &Path, size: u64) {
        use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
        if size < self.offset {
            *self = Self::default();
        }
        if self.child || size == self.offset {
            return;
        }
        let Ok(file) = std::fs::File::open(path) else { return };
        let mut reader = BufReader::new(file);
        if self.offset == 0 {
            let mut first = String::new();
            if reader.by_ref().take(512 << 10).read_line(&mut first).is_err() || !first.ends_with('\n') {
                return;
            }
            if let Ok(meta) = serde_json::from_str::<serde_json::Value>(&first) {
                let source = &meta["payload"]["source"];
                self.child = source.get("subagent").is_some() || source == "subagent";
                if self.child {
                    return;
                }
                self.project = ultimo_nome(meta["payload"]["cwd"].as_str().unwrap_or(""));
            }
        }
        let from = self.offset.max(size.saturating_sub(1024 << 10));
        if reader.seek(SeekFrom::Start(from)).is_err() {
            return;
        }
        let mut buf = Vec::new();
        if reader.take(size - from).read_to_end(&mut buf).is_err() {
            return;
        }
        let Some(end) = buf.iter().rposition(|&b| b == b'\n') else { return };
        for line in buf[..end].split(|&b| b == b'\n').skip(usize::from(from > self.offset)) {
            let Ok(record) = serde_json::from_slice::<serde_json::Value>(line) else { continue };
            if let Some(at) = record["timestamp"].as_str().and_then(data_ms) {
                self.ingest(&record, at);
            }
        }
        self.offset = from + end as u64 + 1;
    }

    fn active(&self, now: i64) -> bool {
        let timeout = if self.trace.activity.waiting() { 6 * 3_600_000 } else { 30 * 60_000 };
        self.started > 0 && now - self.trace.last < timeout
    }
}

/// o limite do plano: quanto já foi usado (%) e quando zera (ms, Unix)
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Limite {
    pub pct: u8,
    pub zera_ms: i64,
}

/// preço por milhão de tokens (entrada, saída, leitura do cache), API da Anthropic (tabela de 03/11/2026); a escrita no
/// cache conta 1,25x a entrada
fn preco(modelo: &str) -> Option<(f64, f64, f64)> {
    let m = modelo.to_ascii_lowercase();
    let tem = |s: &str| m.contains(s);
    Some(if tem("fable-5-2") || tem("mythos-5-2") {
        (8.0, 40.0, 0.20)
    } else if tem("fable") || tem("mythos") {
        (10.0, 50.0, 1.0)
    } else if tem("opus-5-5") {
        (4.0, 20.0, 0.20)
    } else if tem("opus-5") || tem("opus-4-8") || tem("opus-4-7") || tem("opus-4-6") || tem("opus-4-5") {
        (5.0, 25.0, 0.50)
    } else if tem("opus") {
        (15.0, 75.0, 1.50)
    } else if tem("sonnet-5-5") {
        (2.0, 10.0, 0.10)
    } else if tem("sonnet-5") {
        (2.0, 10.0, 0.20)
    } else if tem("sonnet") {
        (3.0, 15.0, 0.30)
    } else if tem("haiku-5-5") {
        (0.10, 0.50, 0.01)
    } else if tem("haiku-4-5") {
        (1.0, 5.0, 0.10)
    } else if tem("haiku") {
        (0.80, 4.0, 0.08)
    } else {
        return None;
    })
}

#[derive(Clone)]
struct Evento {
    ts: i64,
    sessao: String,
    modelo: String,
    entrada: u64,
    saida: u64,
    cache_w: u64,
    cache_r: u64,
}

struct Arquivo {
    lido: u64,
    mtime: SystemTime,
    sessao: String,
}

#[derive(Default)]
struct Leitor {
    arquivos: HashMap<PathBuf, Arquivo>,
    /// id da mensagem -> uso (a mesma mensagem vem em várias linhas)
    eventos: HashMap<String, Evento>,
    /// sessão -> (nome, pasta), dos registros "agent-name"/"custom-title" e do "cwd"
    nomes: HashMap<String, (String, String)>,
    /// a sessão escrita por último (para mostrar quando nenhuma trabalha)
    ultima: (String, Option<SystemTime>),
    varrido_em: Option<std::time::Instant>,
    antes: Vec<Viva>,
    fim: Option<Viva>,
    fim_seq: u64,
    prompt_ms: [i64; 2],
    codex: HashMap<PathBuf, CodexSession>,
    activities: HashMap<String, ActivityTrace>,
}

static LIGADO: AtomicBool = AtomicBool::new(false);
static RODANDO: AtomicBool = AtomicBool::new(false);
static ESTADO: Mutex<Option<Estado>> = Mutex::new(None);
static AVISO: Mutex<Option<fn()>> = Mutex::new(None);

/// liga ou desliga a leitura; `mudou` roda (na thread de leitura) quando o que a Ilha mostra mudou
pub fn liga(on: bool, mudou: fn()) {
    *AVISO.lock().unwrap() = Some(mudou);
    LIGADO.store(on, Ordering::Relaxed);
    if !on {
        *ESTADO.lock().unwrap() = None;
        return;
    }
    if !RODANDO.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            crate::log!("claude: lendo o uso local do Claude Code");
            let mut l = Leitor::default();
            while LIGADO.load(Ordering::Relaxed) {
                let novo = l.passo();
                let mudou = {
                    let mut g = ESTADO.lock().unwrap();
                    let m = g.as_ref() != Some(&novo);
                    *g = Some(novo);
                    m
                };
                if mudou {
                    if let Some(f) = *AVISO.lock().unwrap() {
                        f();
                    }
                }

                let ativo = ESTADO.lock().unwrap().as_ref().is_some_and(|e| e.ativo);
                std::thread::sleep(Duration::from_millis(if ativo { 1500 } else { 2500 }));
            }
            RODANDO.store(false, Ordering::Relaxed);
            crate::log!("claude: leitura parada");
        });
    }
}
pub fn ligado() -> bool {
    LIGADO.load(Ordering::Relaxed)
}
pub fn estado() -> Estado {
    ESTADO.lock().unwrap().clone().unwrap_or_default()
}

fn pasta_claude() -> PathBuf {
    let base = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|x| !x.is_empty()).map(PathBuf::from);
    base.unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".claude"))
}
fn dias_civis(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn data_civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}
fn agora_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
/// meia-noite de hoje no horário local, em ms Unix
fn meia_noite_ms() -> i64 {
    let t = unsafe { GetLocalTime() };
    agora_ms() - ((t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64) * 1000 + t.wMilliseconds as i64)
}

// ---- leitura de JSON sem montar a árvore: as linhas das conversas podem ter centenas de KB (saídas de comandos). As
// chaves procuradas aparecem só na estrutura; dentro de textos as aspas vêm escapadas (\"), então `"chave":` não casa lá

fn valor_str<'a>(l: &'a str, chave: &str) -> Option<&'a str> {
    let pad = format!("\"{chave}\":\"");
    let i = l.find(&pad)? + pad.len();
    let b = l.as_bytes();
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return l.get(i..j),
            _ => j += 1,
        }
    }
    None
}
fn valor_num(l: &str, chave: &str) -> u64 {
    let pad = format!("\"{chave}\":");
    let Some(i) = l.find(&pad) else { return 0 };
    l[i + pad.len()..].trim_start().bytes().take_while(|c| c.is_ascii_digit()).fold(0u64, |a, c| a * 10 + (c - b'0') as u64)
}
/// tira os escapes simples de um texto JSON (os nomes de sessão e as pastas)
fn desescapa(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('n') => o.push(' '),
            Some('t') => o.push(' '),
            Some('u') => {
                let h: String = it.by_ref().take(4).collect();
                if let Some(ch) = u32::from_str_radix(&h, 16).ok().and_then(char::from_u32) {
                    o.push(ch);
                }
            }
            Some(x) => o.push(x),
            None => {}
        }
    }
    o
}
/// "2026-12-07T16:57:12.345Z" -> ms Unix
fn data_ms(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let ms = if s.as_bytes().get(19) == Some(&b'.') { s.get(20..23).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) } else { 0 };
    // dias desde 1970 (algoritmo de Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let dias = era * 146097 + doe - 719468;
    Some(((dias * 24 + h) * 60 + mi) * 60_000 + se * 1000 + ms)
}
fn ultimo_nome(p: &str) -> String {
    p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

/// processo ainda vivo
fn vivo(pid: u32) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(h);
        ok
    }
}

struct SessaoViva {
    id: String,
    nome: String,
    pasta: String,
    desde: i64,
    waiting: Option<Activity>,
}

impl Leitor {
    /// as sessões abertas que estão trabalhando ("busy"), pelos arquivos que o Claude Code mantém em .claude\sessions
    fn sessoes_ativas(&self) -> Vec<SessaoViva> {
        let mut v = Vec::new();
        let Ok(rd) = std::fs::read_dir(pasta_claude().join("sessions")) else { return v };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            let waiting = match valor_str(&t, "status") {
                Some("busy") => None,
                Some("waiting_for_input") => Some(Activity::Asking),
                Some("waiting_for_permission") => Some(Activity::Approval),
                _ => continue,
            };
            let pasta = desescapa(valor_str(&t, "cwd").unwrap_or(""));
            if pasta.to_ascii_lowercase().contains("wacos-siri") {
                continue; // o Claude aberto pela própria Siri/Ilha
            }
            let pid = valor_num(&t, "pid") as u32;
            if pid == 0 || !vivo(pid) {
                continue; // fechou sem marcar "idle"
            }
            let st = valor_num(&t, "statusUpdatedAt") as i64;
            v.push(SessaoViva { id: valor_str(&t, "sessionId").unwrap_or("").to_string(), nome: desescapa(valor_str(&t, "name").unwrap_or("")), pasta, desde: st, waiting });
        }
        v.sort_by_key(|s| -s.desde);
        v
    }

    /// procura conversas novas ou mexidas (das últimas 24 h) e lê o que entrou desde a última vez
    fn varre(&mut self, tudo: bool) {
        let raiz = pasta_claude().join("projects");
        let corte = SystemTime::now() - Duration::from_secs(24 * 3600);
        let mut achados: Vec<(PathBuf, SystemTime, String)> = Vec::new();
        if tudo {
            let Ok(rd) = std::fs::read_dir(&raiz) else { return };
            for proj in rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
                let Ok(rd2) = std::fs::read_dir(proj.path()) else { continue };
                for e in rd2.flatten() {
                    let p = e.path();
                    let Ok(md) = e.metadata() else { continue };
                    if md.is_dir() {
                        // os subagentes: <sessão>\subagents\*.jsonl contam para a sessão
                        let sess = e.file_name().to_string_lossy().to_string();
                        if let Ok(rd3) = std::fs::read_dir(p.join("subagents")) {
                            for s in rd3.flatten() {
                                let Ok(m3) = s.metadata() else { continue };
                                let mt = m3.modified().unwrap_or(UNIX_EPOCH);
                                if mt >= corte && s.path().extension().and_then(|x| x.to_str()) == Some("jsonl") {
                                    achados.push((s.path(), mt, sess.clone()));
                                }
                            }
                        }
                        continue;
                    }
                    let mt = md.modified().unwrap_or(UNIX_EPOCH);
                    if mt >= corte && p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                        let sess = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                        achados.push((p, mt, sess));
                    }
                }
            }
        } else {
            // entre as varreduras, só os arquivos já conhecidos (um stat cada)
            for (p, a) in &self.arquivos {
                if let Ok(md) = std::fs::metadata(p) {
                    let mt = md.modified().unwrap_or(UNIX_EPOCH);
                    if mt != a.mtime || md.len() != a.lido {
                        achados.push((p.clone(), mt, a.sessao.clone()));
                    }
                }
            }
        }
        for (p, mt, sess) in achados {
            self.le(&p, mt, &sess);
        }
    }

    fn le(&mut self, p: &Path, mt: SystemTime, sess: &str) {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut f) = std::fs::File::open(p) else { return };
        let tam = f.metadata().map(|m| m.len()).unwrap_or(0);
        let a = self.arquivos.entry(p.to_path_buf()).or_insert(Arquivo { lido: 0, mtime: UNIX_EPOCH, sessao: sess.to_string() });
        if tam < a.lido {
            a.lido = 0; // reescrito: lê de novo (os ids repetidos só sobrescrevem)
        }
        a.mtime = mt;
        if tam == a.lido {
            return;
        }
        if f.seek(SeekFrom::Start(a.lido)).is_err() {
            return;
        }
        let mut buf = Vec::with_capacity((tam - a.lido).min(64 << 20) as usize);
        if f.take(64 << 20).read_to_end(&mut buf).is_err() {
            return;
        }
        // só as linhas completas; a última, ainda sendo escrita, fica para a próxima volta
        let Some(fim) = buf.iter().rposition(|&c| c == b'\n') else { return };
        a.lido += fim as u64 + 1;
        if self.ultima.1.is_none_or(|u| mt > u) && !p.components().any(|c| c.as_os_str() == "subagents") {
            self.ultima = (sess.to_string(), Some(mt));
        }
        let texto = String::from_utf8_lossy(&buf[..fim]);
        let main = !p.components().any(|c| c.as_os_str() == "subagents");
        for l in texto.lines() {
            if main && l.len() <= 512 << 10 && l.contains("\"timestamp\"") {
                if self.activities.contains_key(sess) || l.contains("\"user\"") {
                    if let Ok(record) = serde_json::from_str::<serde_json::Value>(l) {
                        if let Some(at) = record["timestamp"].as_str().and_then(data_ms) {
                            if at > self.prompt_ms[0] && claude_prompt(&record) {
                                self.prompt_ms[0] = at;
                            }
                            if let Some(trace) = self.activities.get_mut(sess) {
                                trace.claude(&record, at);
                            }
                        }
                    }
                }
            }
            self.linha(l, sess);
        }
    }

    fn linha(&mut self, l: &str, sess: &str) {
        // o tipo do registro é a primeira chave "type" no nível de cima; as mensagens do assistente começam por
        // "parentUuid", então procura o "type":"assistant" do registro (não o do "message", que é "message")
        if l.contains("\"type\":\"agent-name\"") {
            if let Some(n) = valor_str(l, "agentName").filter(|n| !n.is_empty()) {
                self.nomes.entry(sess.to_string()).or_default().0 = desescapa(n);
            }
            return;
        }
        if l.contains("\"type\":\"custom-title\"") {
            if let Some(n) = valor_str(l, "customTitle").filter(|n| !n.is_empty()) {
                self.nomes.entry(sess.to_string()).or_default().0 = desescapa(n);
            }
            return;
        }
        if !l.contains("\"type\":\"assistant\"") {
            return;
        }
        let Some(ui) = l.find("\"usage\":{") else { return };
        // os números vêm logo no começo do "usage" (depois dele vêm objetos aninhados, que não interessam)
        let u = l.get(ui..ui + 900).unwrap_or(&l[ui..]);
        let Some(id) = l.find("\"id\":\"msg_").and_then(|i| valor_str(&l[i..], "id")) else { return };
        let modelo = valor_str(l, "model").unwrap_or("");
        if modelo == "<synthetic>" {
            return;
        }
        let ts = valor_str(l, "timestamp").and_then(data_ms).unwrap_or(0);
        if let Some(c) = valor_str(l, "cwd") {
            let n = self.nomes.entry(sess.to_string()).or_default();
            if n.1.is_empty() {
                n.1 = ultimo_nome(&desescapa(c));
            }
        }
        let e = Evento {
            ts,
            sessao: sess.to_string(),
            modelo: modelo.to_string(),
            entrada: valor_num(u, "input_tokens"),
            saida: valor_num(u, "output_tokens"),
            cache_w: valor_num(u, "cache_creation_input_tokens"),
            cache_r: valor_num(u, "cache_read_input_tokens"),
        };
        self.eventos.insert(id.to_string(), e);
    }

    fn codex_ativas(&mut self) -> Vec<Viva> {
        let agora = agora_ms();
        let raiz = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".codex").join("sessions");
        let mut dirs = Vec::new();
        let st = unsafe { GetLocalTime() };
        let hoje = dias_civis(st.wYear as i64, st.wMonth as i64, st.wDay as i64);
        for d in 0..2i64 {
            let (y, m, dd) = data_civil(hoje - d);
            dirs.push(raiz.join(format!("{y:04}")).join(format!("{m:02}")).join(format!("{dd:02}")));
        }
        let mut v = Vec::new();
        let mut vistos = Vec::new();
        for dir in dirs {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("jsonl") {
                    continue;
                }
                let Ok(md) = std::fs::metadata(&p) else { continue };
                if md.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|elapsed| elapsed.as_secs() > 6 * 3600) {
                    continue;
                }
                vistos.push(p.clone());
                let ent = self.codex.entry(p.clone()).or_default();
                ent.read(&p, md.len());
                self.prompt_ms[1] = self.prompt_ms[1].max(ent.prompt_ms);
                if ent.active(agora) {
                    let id = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    let (activity, activity_ms) = ent.trace.visible(ent.started, agora);
                    v.push(Viva { id, codex: true, nome: ent.project.clone(), projeto: ent.project.clone(), desde_ms: ent.started, activity, activity_ms });
                }
            }
        }
        self.codex.retain(|k, _| vistos.contains(k));
        v
    }

    fn passo(&mut self) -> Estado {
        // tudo a cada 15 s (conversas novas); no resto, só os arquivos conhecidos
        let tudo = self.varrido_em.is_none_or(|t| t.elapsed() >= Duration::from_secs(15));
        if tudo {
            self.varrido_em = Some(std::time::Instant::now());
        }
        let vivas = self.sessoes_ativas();
        let codex = self.codex_ativas();
        self.activities.retain(|id, _| vivas.iter().any(|v| v.id == *id));
        let mut new_session = false;
        for v in &vivas {
            if !self.activities.contains_key(&v.id) {
                self.activities.insert(v.id.clone(), ActivityTrace::default());
                new_session = true;
            }
        }
        self.varre(tudo || new_session);
        let agora = agora_ms();
        // esquece o que passou de 7 dias (a sessão de hoje fica inteira)
        self.eventos.retain(|_, e| agora - e.ts < 7 * 86_400_000);

        let mut lista: Vec<Viva> = vivas
            .iter()
            .map(|v| {
                let (n, p) = self.nomes.get(&v.id).cloned().unwrap_or_default();
                let (activity, activity_ms) = v.waiting.map(|a| (a, v.desde)).unwrap_or_else(|| self.activities[&v.id].visible(v.desde, agora));
                Viva { id: v.id.clone(), codex: false, nome: if v.nome.is_empty() { n } else { v.nome.clone() }, projeto: if v.pasta.is_empty() { p } else { ultimo_nome(&v.pasta) }, desde_ms: v.desde, activity, activity_ms }
            })
            .collect();
        lista.extend(codex.iter().cloned());
        for a in std::mem::take(&mut self.antes) {
            if a.codex && !self.codex.iter().any(|(path, session)| session.completed && path.file_stem().and_then(|s| s.to_str()) == Some(a.id.as_str())) {
                continue;
            }
            if !lista.iter().any(|x| x.id == a.id) && agora - a.desde_ms > 4_000 {
                self.fim = Some(a);
                self.fim_seq += 1;
            }
        }
        self.antes = lista.clone();
        let mut est = Estado { ativo: !lista.is_empty(), n_ativos: lista.len(), pronto: true, claude_ativos: vivas.len(), codex_ativos: codex.len(), vivas: lista, fim: self.fim.clone(), fim_seq: self.fim_seq, prompt_ms: self.prompt_ms, ..Default::default() };
        let sess = if let Some(v) = vivas.first() {
            est.desde_ms = v.desde;
            est.nome = v.nome.clone();
            est.projeto = ultimo_nome(&v.pasta);
            v.id.clone()
        } else {
            self.ultima.0.clone()
        };
        if let Some((n, p)) = self.nomes.get(&sess) {
            if est.nome.is_empty() {
                est.nome = n.clone();
            }
            if est.projeto.is_empty() {
                est.projeto = p.clone();
            }
        }
        let hoje = meia_noite_ms();
        let mut evs: Vec<&Evento> = self.eventos.values().collect();
        evs.sort_by_key(|e| e.ts);
        // a janela de 5 h: começa na hora cheia (UTC) da primeira mensagem depois de uma janela fechada
        const H5: i64 = 5 * 3_600_000;
        let (mut ini, mut ult) = (i64::MIN, i64::MIN);
        let mut janela = Uso::default();
        for e in &evs {
            if !sess.is_empty() && e.sessao == sess {
                est.sessao.soma(e);
            }
            if e.ts >= hoje {
                est.hoje.soma(e);
            }
            // as janelas saem só das últimas 24 h: toda conversa com mensagem nesse tempo foi mexida nesse tempo e está
            // lida inteira; com o histórico mais velho (lido ou não, conforme o arquivo) o começo da janela pulava
            if agora - e.ts > 86_400_000 {
                continue;
            }
            if ini == i64::MIN || e.ts >= ini + H5 || e.ts - ult >= H5 {
                ini = e.ts - e.ts.rem_euclid(3_600_000);
                janela = Uso::default();
            }
            ult = e.ts;
            janela.soma(e);
        }
        if ini != i64::MIN && agora < ini + H5 {
            est.janela = janela;
            est.janela_fim_ms = ini + H5;
        }
        est.limite_5h = limite_5h(agora);
        // com o limite de verdade, o fim da janela é o dele
        if let Some(l) = est.limite_5h.filter(|l| l.zera_ms > 0) {
            est.janela_fim_ms = l.zera_ms;
        }
        est
    }
}

/// uma leitura só, na hora (o modo foto do Shell)
pub fn ler_uma_vez() -> Estado {
    Leitor::default().passo()
}
/// números de exemplo (modo foto com --exemplo: prints sem nada pessoal)
pub fn exemplo() -> Estado {
    let u = |e, s, w, r, c| Uso { entrada: e, saida: s, cache_w: w, cache_r: r, custo: c, sem_preco: false };
    Estado {
        ativo: true,
        n_ativos: 2,
        nome: "Refactor the parser".into(),
        projeto: "my-app".into(),
        desde_ms: agora_ms() - 134_000,
        sessao: u(1_200, 48_000, 210_000, 3_900_000, 3.12),
        janela: u(4_100, 162_000, 690_000, 12_400_000, 11.40),
        janela_fim_ms: agora_ms() + 2 * 3_600_000 + 13 * 60_000,
        hoje: u(9_800, 410_000, 1_700_000, 31_000_000, 27.85),
        pronto: true,
        limite_5h: Some(Limite { pct: 31, zera_ms: agora_ms() + 2 * 3_600_000 + 13 * 60_000 }),
        vivas: vec![
            Viva { id: "a".into(), codex: false, nome: "Refactor the parser".into(), projeto: "my-app".into(), desde_ms: agora_ms() - 134_000, ..Default::default() },
            Viva { id: "b".into(), codex: true, nome: "api-server".into(), projeto: "api-server".into(), desde_ms: agora_ms() - 47_000, ..Default::default() },
        ],
        claude_ativos: 1,
        codex_ativos: 1,
        fim: Some(Viva { id: "c".into(), codex: false, nome: "Fix login bug".into(), projeto: "web".into(), desde_ms: agora_ms() - 312_000, ..Default::default() }),
        fim_seq: 0,
        prompt_ms: [0; 2],
    }
}
/// O limite de verdade da janela de 5 h só o Claude Code sabe, e ele só os passa para a linha de status do
/// terminal (`rate_limits` na entrada dela). A linha de status do Token Optimizer grava essa parte em
/// `.claude/token-optimizer/rate-limits.json`; lido quando tem menos de 15 min (o app para desktop não roda linha de
/// status, então o arquivo só anda com o Claude Code aberto num terminal). Sem ele, ficam só as estimativas.
fn limite_5h(agora: i64) -> Option<Limite> {
    const FRESCO_MS: i64 = 15 * 60_000;
    let t = std::fs::read_to_string(pasta_claude().join("token-optimizer").join("rate-limits.json")).ok()?;
    let quando = valor_num(&t, "timestamp") as i64;
    if quando <= 0 || agora - quando > FRESCO_MS || quando - agora > FRESCO_MS {
        return None;
    }
    let i = t.find("\"five_hour\":{")?;
    let o = &t[i..];
    let o = &o[..o.find('}')?];
    if !o.contains("\"used_percentage\":") {
        return None;
    }
    let pct = valor_num(o, "used_percentage").min(100) as u8;
    let zera = valor_num(o, "resets_at") as i64 * 1000;
    // já zerou depois da leitura: o número não vale mais
    if zera > 0 && zera <= agora {
        return None;
    }
    Some(Limite { pct, zera_ms: zera })
}

/// 1234 -> "1,2 mil"-style curto, sem locale: 950, 12k, 1.2M, 3.4B
pub fn curto(n: u64) -> String {
    let f = n as f64;
    if n < 1000 {
        format!("{n}")
    } else if n < 100_000 {
        format!("{:.1}k", f / 1e3).replace(".0k", "k")
    } else if n < 1_000_000 {
        format!("{:.0}k", f / 1e3)
    } else if n < 100_000_000 {
        format!("{:.1}M", f / 1e6).replace(".0M", "M")
    } else if n < 1_000_000_000 {
        format!("{:.0}M", f / 1e6)
    } else {
        format!("{:.1}B", f / 1e9)
    }
}
/// "$0.42", "$12", "<$0.01"
pub fn dolar(v: f64) -> String {
    if v <= 0.0 {
        "$0".into()
    } else if v < 0.01 {
        "<$0.01".into()
    } else if v < 100.0 {
        format!("${v:.2}")
    } else {
        format!("${v:.0}")
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_commands_follow_user_events_even_within_a_turn() {
        let mut session = CodexSession::default();
        let event = |kind| json!({"type":"event_msg","payload":{"type":kind}});
        let completed = |kind| json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":kind}}});
        session.ingest(&event("task_started"), 100);
        session.ingest(&json!({"type":"response_item","payload":{"type":"message","role":"user"}}), 120);
        assert_eq!(session.prompt_ms, 0);
        session.ingest(&completed("UserMessage"), 200);
        session.ingest(&completed("CommandExecution"), 300);
        session.ingest(&completed("AgentMessage"), 400);
        assert_eq!(session.prompt_ms, 200);
        session.ingest(&event("user_message"), 500);
        session.ingest(&event("task_complete"), 600);
        session.ingest(&completed("UserMessage"), 200);
        assert_eq!(session.prompt_ms, 500);
        assert!(session.completed);
    }

    #[test]
    fn command_reader_waits_for_complete_lines_and_skips_child_sessions() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("wacos-command-{}.jsonl", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
        let mut session = CodexSession::default();
        let prompt = json!({"timestamp":"2026-01-01T00:00:01.125Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage"}}});
        writeln!(file, "{}", json!({"type":"session_meta","payload":{"source":"desktop"}})).unwrap();
        write!(file, "{prompt}").unwrap();
        session.read(&path, file.metadata().unwrap().len());
        assert_eq!(session.prompt_ms, 0);
        writeln!(file).unwrap();
        session.read(&path, file.metadata().unwrap().len());
        assert_eq!(session.prompt_ms, data_ms("2026-01-01T00:00:01.125Z").unwrap());
        drop(file);
        for source in [json!("subagent"), json!({"subagent":{"thread_spawn":{}}})] {
            let meta = json!({"type":"session_meta","payload":{"source":source}});
            let data = format!("{meta}\n{prompt}\n");
            std::fs::write(&path, &data).unwrap();
            let mut child = CodexSession::default();
            child.read(&path, data.len() as u64);
            assert!(child.child && child.prompt_ms == 0);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn claude_commands_ignore_tool_results_and_injected_context() {
        let mut record = json!({"type":"user","message":{"content":"build the app"}});
        assert!(claude_prompt(&record));
        for key in ["isMeta", "isCompactSummary", "isSidechain"] {
            record[key] = json!(true);
            assert!(!claude_prompt(&record));
            record[key] = json!(false);
        }
        for content in [json!("  "), json!("<task-notification>done"), json!("[Request interrupted by user]"),
            json!([{"type":"text","text":"output"},{"type":"tool_result"}])] {
            record["message"]["content"] = content;
            assert!(!claude_prompt(&record));
        }
        record["message"]["content"] = json!([{"type":"text","text":"keep going"}]);
        assert!(claude_prompt(&record));
        record["cwd"] = json!("C:\\WacOS-Siri");
        assert!(!claude_prompt(&record));
    }

    #[test]
    fn codex_activity_tracks_turns_and_ignores_unrelated_content() {
        let mut session = CodexSession::default();
        let event = |kind: &str| json!({"type":"event_msg","payload":{"type":kind}});
        session.ingest(&event("task_started"), 1000);
        assert_eq!(session.trace.visible(1000, 1300), (Activity::Starting, 1000));
        session.ingest(&json!({"type":"response_item","payload":{"type":"reasoning"}}), 4000);
        session.ingest(&event("token_count"), 5000);
        assert!(session.active(60_000));
        assert_eq!(session.trace.visible(1000, 60_000), (Activity::Thinking, 4000));
        session.ingest(&json!({"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch"}}), 61_000);
        session.ingest(&json!({"type":"response_item","payload":{"type":"custom_tool_call_output","output":{"type":"task_complete"}}}), 62_000);
        assert_eq!(session.trace.visible(1000, 62_200), (Activity::Editing, 61_000));
        assert_eq!(session.trace.visible(1000, 64_000), (Activity::Thinking, 63_600));
        session.ingest(&event("turn_aborted"), 65_000);
        session.ingest(&json!({"type":"response_item","payload":{"type":"message","role":"user"}}), 66_000);
        assert!(!session.active(67_000) && !session.completed);
        session.ingest(&event("task_started"), 70_000);
        session.ingest(&event("agent_message"), 73_000);
        assert_eq!(session.trace.visible(70_000, 74_000), (Activity::Responding, 73_000));
        session.ingest(&event("task_complete"), 75_000);
        assert!(!session.active(76_000) && session.completed);
    }

    #[test]
    fn async_question_outlives_tool_acknowledgement() {
        let mut session = CodexSession::default();
        session.ingest(&json!({"type":"response_item","payload":{"type":"function_call","name":"request_user_input_async"}}), 1000);
        session.ingest(&json!({"type":"response_item","payload":{"type":"function_call_output"}}), 1200);
        session.ingest(&json!({"type":"response_item","payload":{"type":"reasoning"}}), 1500);
        assert!(session.active(3_600_000));
        assert_eq!(session.trace.visible(1000, 3_600_000), (Activity::Asking, 1000));
        session.ingest(&json!({"type":"response_item","payload":{"type":"message","role":"user"}}), 3_601_000);
        assert_eq!(session.trace.visible(1000, 3_601_000), (Activity::Thinking, 3_601_000));
        assert!(!session.active(7_201_000));
    }

    #[test]
    fn claude_activity_uses_blocks_and_ignores_sidechains() {
        let mut trace = ActivityTrace::default();
        trace.claude(&json!({"type":"assistant","message":{"content":[{"type":"thinking"},{"type":"tool_use","name":"Read"}]}}), 5000);
        trace.claude(&json!({"type":"call-started","name":"Bash","isSidechain":true}), 5100);
        assert_eq!(trace.visible(1000, 5200), (Activity::Reading, 5000));
        trace.claude(&json!({"type":"call-started","name":"Bash"}), 5300);
        assert_eq!(trace.activity, Activity::Running);
        trace.claude(&json!({"type":"call-started","name":"ExitPlanMode"}), 5400);
        assert_eq!(trace.activity, Activity::Approval);
        trace.claude(&json!({"type":"user","message":{"content":[{"type":"tool_result"}]}}), 5500);
        assert_eq!(trace.visible(1000, 5600), (Activity::Thinking, 5500));
        trace.claude(&json!({"type":"assistant","message":{"content":[{"type":"text","text":"AskUserQuestion"}]}}), 5700);
        assert_eq!(trace.activity, Activity::Responding);
        trace.claude(&json!({"type":"call-started","name":"AskUserQuestion"}), 5800);
        assert_eq!(trace.visible(1000, 5900), (Activity::Asking, 5800));
        assert_eq!(trace.visible(6300, 6500), (Activity::Starting, 6300));
    }

    #[test]
    fn datas() {
        assert_eq!(data_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(data_ms("2026-12-07T16:57:12.345Z"), Some(1_796_662_632_345));
    }
    #[test]
    fn chaves() {
        let l = r#"{"type":"assistant","message":{"model":"claude-opus-5-5","id":"msg_1","content":[{"type":"text","text":"\"usage\":{\"output_tokens\":99}"}],"usage":{"input_tokens":2,"cache_creation_input_tokens":50,"cache_read_input_tokens":1000,"output_tokens":7}},"timestamp":"2026-12-07T16:57:12.345Z"}"#;
        let mut le = Leitor::default();
        le.linha(l, "s");
        let e = &le.eventos["msg_1"];
        assert_eq!((e.entrada, e.cache_w, e.cache_r, e.saida), (2, 50, 1000, 7));
        assert_eq!(e.modelo, "claude-opus-5-5");
    }
    #[test]
    fn limites_json() {
        let t = r#"{"five_hour":{"used_percentage":31.5,"resets_at":1796602800},"timestamp":1796592322800,"source":"statusline"}"#;
        let i = t.find("\"five_hour\":{").unwrap();
        let o = &t[i..];
        let o = &o[..o.find('}').unwrap()];
        assert_eq!(valor_num(o, "used_percentage"), 31);
        assert_eq!(valor_num(o, "resets_at"), 1796602800);
    }
    #[test]
    fn numeros() {
        assert_eq!(curto(950), "950");
        assert_eq!(curto(12_000), "12k");
        assert_eq!(curto(1_250_000), "1.2M");
    }
}
