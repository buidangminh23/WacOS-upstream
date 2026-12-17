use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const PIPE: &str = r"\\.\pipe\wacos-ilha-claude";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

enum Evento {
    Notch(Option<String>),
    Filho(String, i32),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let filho_args: Vec<String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].to_vec(),
        None => Vec::new(),
    };
    let mut entrada = String::new();
    let _ = std::io::stdin().read_to_string(&mut entrada);
    let valor: serde_json::Value = serde_json::from_str(&entrada).unwrap_or(serde_json::Value::Null);
    let evento = valor.get("hook_event_name").and_then(|e| e.as_str()).unwrap_or("");
    let (tx, rx) = mpsc::channel::<Evento>();
    let mut filho_vivo = inicia_filho(&filho_args, &entrada, tx.clone());
    let notch = if evento == "PermissionRequest" { conecta_notch(&valor, tx.clone()) } else { false };
    let mut notch_vivo = notch;
    let mut resposta_filho: Option<(String, i32)> = None;
    loop {
        if !notch_vivo && !filho_vivo.is_some() {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(700)) {
            Ok(Evento::Notch(Some(linha))) => {
                if let Some(saida) = saida_da_decisao(&linha) {
                    mata(&mut filho_vivo);
                    print!("{saida}");
                    let _ = std::io::stdout().flush();
                    std::process::exit(0);
                }
                notch_vivo = false;
            }
            Ok(Evento::Notch(None)) => notch_vivo = false,
            Ok(Evento::Filho(saida, codigo)) => {
                filho_vivo = None;
                if !saida.trim().is_empty() || codigo != 0 {
                    resposta_filho = Some((saida, codigo));
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if notch_vivo && filho_vivo.is_none() && respondido_no_app(&valor) {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some((saida, codigo)) = resposta_filho {
        print!("{saida}");
        let _ = std::io::stdout().flush();
        std::process::exit(codigo);
    }
    std::process::exit(0);
}

fn inicia_filho(args: &[String], entrada: &str, tx: mpsc::Sender<Evento>) -> Option<u32> {
    let (prog, resto) = args.split_first()?;
    let mut filho = Command::new(prog).args(resto).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).creation_flags(CREATE_NO_WINDOW).spawn().ok()?;
    let pid = filho.id();
    if let Some(mut si) = filho.stdin.take() {
        let txt = entrada.to_string();
        std::thread::spawn(move || {
            let _ = si.write_all(txt.as_bytes());
        });
    }
    std::thread::spawn(move || {
        let mut saida = String::new();
        if let Some(mut so) = filho.stdout.take() {
            let _ = so.read_to_string(&mut saida);
        }
        let codigo = filho.wait().ok().and_then(|s| s.code()).unwrap_or(0);
        let _ = tx.send(Evento::Filho(saida, codigo));
    });
    Some(pid)
}

fn mata(pid: &mut Option<u32>) {
    if let Some(p) = pid.take() {
        let _ = Command::new("taskkill").args(["/PID", &p.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).status();
    }
}

fn conecta_notch(valor: &serde_json::Value, tx: mpsc::Sender<Evento>) -> bool {
    let mut arquivo = None;
    for _ in 0..10 {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(f) => {
                arquivo = Some(f);
                break;
            }
            Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return false,
        }
    }
    let Some(mut f) = arquivo else { return false };
    let mut v = valor.clone();
    if let Some(o) = v.as_object_mut() {
        o.insert("agent".into(), serde_json::Value::String("claude".into()));
    }
    let linha = format!("{}\n", v);
    if f.write_all(linha.as_bytes()).is_err() {
        return false;
    }
    std::thread::spawn(move || {
        let mut leitor = BufReader::new(f);
        let mut resposta = String::new();
        let r = match leitor.read_line(&mut resposta) {
            Ok(n) if n > 0 => Some(resposta.trim().to_string()),
            _ => None,
        };
        let _ = tx.send(Evento::Notch(r));
    });
    true
}

fn saida_da_decisao(linha: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(linha).ok()?;
    let d = v.get("decision")?.clone();
    Some(serde_json::json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": d } }).to_string())
}

fn respondido_no_app(valor: &serde_json::Value) -> bool {
    let Some(caminho) = valor.get("transcript_path").and_then(|p| p.as_str()) else { return false };
    let nome = valor.get("tool_name").and_then(|n| n.as_str()).unwrap_or("");
    let entrada = valor.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    let Ok(mut f) = std::fs::File::open(caminho) else { return false };
    let tamanho = f.metadata().map(|m| m.len()).unwrap_or(0);
    let inicio = tamanho.saturating_sub(4 * 1024 * 1024);
    use std::io::Seek;
    if f.seek(std::io::SeekFrom::Start(inicio)).is_err() {
        return false;
    }
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() {
        return false;
    }
    let texto = String::from_utf8_lossy(&bytes);
    let linhas: Vec<&str> = texto.lines().collect();
    let mut achado: Option<(usize, String)> = None;
    for (i, l) in linhas.iter().enumerate() {
        if !l.contains("\"tool_use\"") || !l.contains(nome) {
            continue;
        }
        let Ok(j) = serde_json::from_str::<serde_json::Value>(l) else { continue };
        let Some(itens) = j.pointer("/message/content").and_then(|c| c.as_array()) else { continue };
        for it in itens {
            if it.get("type").and_then(|t| t.as_str()) == Some("tool_use") && it.get("name").and_then(|n| n.as_str()) == Some(nome) && it.get("input") == Some(&entrada) {
                if let Some(id) = it.get("id").and_then(|x| x.as_str()) {
                    achado = Some((i, id.to_string()));
                }
            }
        }
    }
    let Some((i, id)) = achado else { return false };
    let alvo = format!("\"tool_use_id\":\"{id}\"");
    linhas[i + 1..].iter().any(|l| l.contains(&alvo))
}
