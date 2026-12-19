const WM_IL_PEDIDO: u32 = WM_APP + 13;
const PEDIDO_PIPE: &str = r"\\.\pipe\wacos-ilha-claude";

#[derive(Clone, Copy, PartialEq)]
enum PedidoTipo {
    Permissao,
    Pergunta,
    Plano,
}

#[derive(Clone)]
struct Pedido {
    id: u64,
    tipo: PedidoTipo,
    codex: bool,
    projeto: String,
    ferramenta: String,
    corpo: String,
    entrada: serde_json::Value,
    sugestoes: serde_json::Value,
    pergunta: usize,
    respostas: serde_json::Map<String, serde_json::Value>,
}

struct PedidoVivo {
    p: Pedido,
    tx: std::sync::mpsc::Sender<String>,
}

static PEDIDOS: std::sync::Mutex<Vec<PedidoVivo>> = std::sync::Mutex::new(Vec::new());
static PEDIDO_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static PEDIDO_LIGADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PEDIDO_ACEITA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PEDIDO_FOTO: Global<Option<Pedido>> = Global::new(None);

fn pedido_atual() -> Option<Pedido> {
    if let Some(p) = PEDIDO_FOTO.get().clone() {
        return Some(p);
    }
    PEDIDOS.lock().ok().and_then(|v| v.first().map(|x| x.p.clone()))
}

fn pedido_fila() -> usize {
    PEDIDOS.lock().map(|v| v.len()).unwrap_or(0)
}

fn pedido_ativo() -> bool {
    pedido_atual().is_some()
}

fn pedido_liga(on: bool) {
    PEDIDO_ACEITA.store(on, Ordering::SeqCst);
    if !on {
        if let Ok(mut v) = PEDIDOS.lock() {
            v.clear();
        }
        return;
    }
    if PEDIDO_LIGADO.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = std::thread::Builder::new().name("ilha-pedido".into()).spawn(pedido_servidor);
}

fn pedido_servidor() {
    use comum::windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX};
    use comum::windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
    let nome: Vec<u16> = PEDIDO_PIPE.encode_utf16().chain(std::iter::once(0)).collect();
    loop {
        let h = unsafe { CreateNamedPipeW(comum::windows::core::PCWSTR(nome.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0), PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, None) };
        if h.is_invalid() {
            std::thread::sleep(std::time::Duration::from_secs(5));
            continue;
        }
        let ok = unsafe { ConnectNamedPipe(h, None) };
        let ligado = ok.is_ok() || unsafe { comum::windows::Win32::Foundation::GetLastError() } == comum::windows::Win32::Foundation::ERROR_PIPE_CONNECTED;
        if !ligado {
            unsafe {
                let _ = comum::windows::Win32::Foundation::CloseHandle(h);
            }
            continue;
        }
        let hv = h.0 as isize;
        let _ = std::thread::Builder::new().name("ilha-pedido-con".into()).spawn(move || pedido_conexao(hv));
    }
}

fn pedido_ler_linha(h: comum::windows::Win32::Foundation::HANDLE) -> Option<String> {
    use comum::windows::Win32::Storage::FileSystem::ReadFile;
    let mut buf = Vec::new();
    let mut b = [0u8; 4096];
    loop {
        let mut n = 0u32;
        if unsafe { ReadFile(h, Some(&mut b), Some(&mut n), None) }.is_err() || n == 0 {
            return None;
        }
        buf.extend_from_slice(&b[..n as usize]);
        if let Some(i) = buf.iter().position(|&c| c == b'\n') {
            buf.truncate(i);
            return String::from_utf8(buf).ok();
        }
        if buf.len() > 4 * 1024 * 1024 {
            return None;
        }
    }
}

fn pedido_conexao(hv: isize) {
    use comum::windows::Win32::Foundation::{CloseHandle, HANDLE};
    use comum::windows::Win32::Storage::FileSystem::{FlushFileBuffers, WriteFile};
    use comum::windows::Win32::System::Pipes::{DisconnectNamedPipe, PeekNamedPipe};
    let h = HANDLE(hv as *mut core::ffi::c_void);
    let fim = |h: HANDLE| unsafe {
        let _ = DisconnectNamedPipe(h);
        let _ = CloseHandle(h);
    };
    if !PEDIDO_ACEITA.load(Ordering::SeqCst) {
        fim(h);
        return;
    }
    let Some(linha) = pedido_ler_linha(h) else {
        fim(h);
        return;
    };
    let Some(p) = pedido_de_json(&linha) else {
        fim(h);
        return;
    };
    let id = p.id;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    if let Ok(mut v) = PEDIDOS.lock() {
        v.push(PedidoVivo { p, tx });
    }
    post(WM_IL_PEDIDO, 1, 0);
    let resposta = loop {
        match rx.recv_timeout(std::time::Duration::from_millis(400)) {
            Ok(r) => break Some(r),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
            Err(_) => {
                let mut disp = 0u32;
                if unsafe { PeekNamedPipe(h, None, 0, None, Some(&mut disp), None) }.is_err() {
                    break None;
                }
            }
        }
    };
    if let Some(r) = resposta {
        let txt = format!("{r}\n");
        let mut n = 0u32;
        unsafe {
            let _ = WriteFile(h, Some(txt.as_bytes()), Some(&mut n), None);
            let _ = FlushFileBuffers(h);
        }
    }
    if let Ok(mut v) = PEDIDOS.lock() {
        v.retain(|x| x.p.id != id);
    }
    post(WM_IL_PEDIDO, 0, 0);
    fim(h);
}

fn pedido_ultimo_nome(c: &str) -> String {
    c.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

fn pedido_de_json(linha: &str) -> Option<Pedido> {
    let v: serde_json::Value = serde_json::from_str(linha).ok()?;
    let ferramenta = v.get("tool_name")?.as_str()?.to_string();
    let entrada = v.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    let sugestoes = v.get("permission_suggestions").cloned().unwrap_or(serde_json::Value::Null);
    let projeto = pedido_ultimo_nome(v.get("cwd").and_then(|c| c.as_str()).unwrap_or(""));
    let codex = v.get("agent").and_then(|a| a.as_str()) == Some("codex");
    let tipo = match ferramenta.as_str() {
        "AskUserQuestion" => PedidoTipo::Pergunta,
        "ExitPlanMode" => PedidoTipo::Plano,
        _ => PedidoTipo::Permissao,
    };
    let s = |k: &str| entrada.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let corpo = match tipo {
        PedidoTipo::Pergunta => String::new(),
        PedidoTipo::Plano => s("plan").lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim_start_matches('#').trim().to_string(),
        PedidoTipo::Permissao => {
            let c = s("command");
            if !c.is_empty() {
                c
            } else if !s("file_path").is_empty() {
                s("file_path")
            } else if !s("url").is_empty() {
                s("url")
            } else if !s("path").is_empty() {
                s("path")
            } else {
                serde_json::to_string(&entrada).unwrap_or_default().chars().take(160).collect()
            }
        }
    };
    if tipo == PedidoTipo::Pergunta && entrada.get("questions").and_then(|q| q.as_array()).is_none_or(|q| q.is_empty()) {
        return None;
    }
    Some(Pedido { id: PEDIDO_SEQ.fetch_add(1, Ordering::Relaxed), tipo, codex, projeto, ferramenta, corpo, entrada, sugestoes, pergunta: 0, respostas: serde_json::Map::new() })
}

fn pedido_questao(p: &Pedido) -> Option<(String, Vec<String>, bool)> {
    let q = p.entrada.get("questions")?.as_array()?.get(p.pergunta)?;
    let texto = q.get("question")?.as_str()?.to_string();
    let multi = q.get("multiSelect").and_then(|m| m.as_bool()).unwrap_or(false);
    let ops = q.get("options")?.as_array()?.iter().filter_map(|o| o.get("label").and_then(|l| l.as_str()).map(|l| l.to_string())).take(4).collect();
    Some((texto, ops, multi))
}

fn pedido_botoes(p: &Pedido) -> Vec<(String, bool)> {
    match p.tipo {
        PedidoTipo::Permissao => {
            let mut b = vec![(tr("Recusar"), false), (tr("Permitir"), true)];
            if p.sugestoes.as_array().is_some_and(|a| !a.is_empty()) {
                b.push((tr("Sempre permitir"), false));
            }
            b
        }
        PedidoTipo::Plano => vec![(tr("Continuar planejando"), false), (tr("Aprovar plano"), true)],
        PedidoTipo::Pergunta => pedido_questao(p).map(|(_, ops, _)| ops.into_iter().enumerate().map(|(i, o)| (o, i == 0)).collect()).unwrap_or_default(),
    }
}

fn pedido_responde(id: u64, r: String) {
    if PEDIDO_FOTO.get().is_some() {
        *PEDIDO_FOTO.get() = None;
        update();
        return;
    }
    if let Ok(v) = PEDIDOS.lock() {
        if let Some(x) = v.iter().find(|x| x.p.id == id) {
            let _ = x.tx.send(r);
        }
    }
}

fn pedido_decisao(d: serde_json::Value) -> String {
    serde_json::json!({ "decision": d }).to_string()
}

fn request_matches(p: &Pedido, pressed: Option<(u64, usize)>, arg: i32) -> bool {
    pressed == Some((p.id, p.pergunta)) && (arg as usize) < pedido_botoes(p).len()
}

fn pedido_clique(pressed: Option<(u64, usize)>, arg: i32) {
    let Some(mut p) = pedido_atual() else { return };
    if !request_matches(&p, pressed, arg) {
        return;
    }
    let i = arg as usize;
    match p.tipo {
        PedidoTipo::Permissao => {
            let d = match i {
                0 => serde_json::json!({ "behavior": "deny", "message": "The user denied this from the WacOS notch" }),
                1 => serde_json::json!({ "behavior": "allow" }),
                _ => serde_json::json!({ "behavior": "allow", "updatedPermissions": p.sugestoes }),
            };
            pedido_responde(p.id, pedido_decisao(d));
        }
        PedidoTipo::Plano => {
            let d = if i == 0 { serde_json::json!({ "behavior": "deny", "message": "The user wants to keep planning before approving" }) } else { serde_json::json!({ "behavior": "allow", "updatedInput": p.entrada }) };
            pedido_responde(p.id, pedido_decisao(d));
        }
        PedidoTipo::Pergunta => {
            let Some((texto, ops, _)) = pedido_questao(&p) else { return };
            let Some(op) = ops.get(i) else { return };
            p.respostas.insert(texto, serde_json::Value::String(op.clone()));
            let total = p.entrada.get("questions").and_then(|q| q.as_array()).map(|q| q.len()).unwrap_or(1);
            if p.pergunta + 1 < total {
                p.pergunta += 1;
                if PEDIDO_FOTO.get().is_some() {
                    *PEDIDO_FOTO.get() = Some(p);
                } else if let Ok(mut v) = PEDIDOS.lock() {
                    if let Some(x) = v.iter_mut().find(|x| x.p.id == p.id) {
                        x.p = p;
                    }
                }
                update();
                return;
            }
            let mut entrada = p.entrada.clone();
            if let Some(o) = entrada.as_object_mut() {
                o.insert("answers".into(), serde_json::Value::Object(p.respostas.clone()));
            }
            pedido_responde(p.id, pedido_decisao(serde_json::json!({ "behavior": "allow", "updatedInput": entrada })));
        }
    }
}

fn pedido_chegou(novo: bool) {
    let st = s();
    if pedido_ativo() {
        st.peek_on = true;
        st.hud_on = false;
        unsafe {
            let _ = KillTimer(st.wnd, TM_PEEK);
        }
        if novo {
            st.mode_at = anim::now() - 90.0;
            st.prev = Mode::Peek;
        }
    } else if st.peek.title.is_empty() {
        st.peek_on = false;
    }
    update();
    start_frames();
}

fn pedido_linhas_botoes() -> usize {
    pedido_atual().map(|p| if pedido_botoes(&p).len() > 3 { 2 } else { 1 }).unwrap_or(1)
}

fn pedido_alt() -> f32 {
    if !pedido_ativo() {
        return 0.0;
    }
    78.0 + 34.0 * (pedido_linhas_botoes() as f32 - 1.0)
}

fn pedido_larg() -> f32 {
    if pedido_ativo() { 100.0 } else { 0.0 }
}

unsafe fn draw_pedido(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF, top: f32) {
    let Some(p) = pedido_atual() else { return };
    let f = fonts();
    let (l, r) = (b.left + 18.0, b.right - 18.0);
    let cor = agente_cor(p.codex);
    let activity = if p.tipo == PedidoTipo::Pergunta { Activity::Asking } else { Activity::Approval };
    let actor = Viva { codex: p.codex, activity, ..Default::default() };
    session_mascot(dc, br, &actor, l + 12.0, top + 22.0, 1.35, claude_tempo(), Gesto::Espia);
    let quem = if p.codex { "Codex" } else { "Claude" };
    let titulo = match p.tipo {
        PedidoTipo::Permissao => format!("{quem} {}", tr("precisa de permissão")),
        PedidoTipo::Pergunta => format!("{quem} {}", tr("está perguntando")),
        PedidoTipo::Plano => format!("{quem} {}", tr("pede aprovação do plano")),
    };
    text(dc, br, &titulo, &f.title, rf(l + 32.0, top + 6.0, r - 120.0, top + 24.0), WHITE);
    let mut lado = p.projeto.clone();
    let fila = pedido_fila();
    if fila > 1 {
        lado = format!("{lado}  +{}", fila - 1);
    }
    text(dc, br, &lado, &f.small_r, rf(r - 140.0, top + 8.0, r, top + 22.0), GRAY);
    let (linha1, linha2) = match p.tipo {
        PedidoTipo::Pergunta => (pedido_questao(&p).map(|q| q.0).unwrap_or_default(), String::new()),
        PedidoTipo::Plano => (p.corpo.clone(), String::new()),
        PedidoTipo::Permissao => (p.ferramenta.clone(), p.corpo.clone()),
    };
    let caixa = rf(l, top + 32.0, r, top + 78.0);
    br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.07)));
    dc.FillRoundedRectangle(&comum::rr(caixa, 10.0, 10.0), br);
    if linha2.is_empty() {
        text(dc, br, &linha1, &f.sub, rf(caixa.left + 10.0, caixa.top + 6.0, caixa.right - 10.0, caixa.bottom - 6.0), WHITE);
    } else {
        text(dc, br, &linha1, &f.small, rf(caixa.left + 10.0, caixa.top + 5.0, caixa.right - 10.0, caixa.top + 19.0), col(cor.r, cor.g, cor.b, 1.0));
        text(dc, br, &linha2, &fonte_painel(12.0, DWRITE_FONT_WEIGHT_NORMAL), rf(caixa.left + 10.0, caixa.top + 21.0, caixa.right - 10.0, caixa.bottom - 5.0), WHITE);
    }
    s().visible_request = Some((p.id, p.pergunta));
    let botoes = pedido_botoes(&p);
    let linhas = if botoes.len() > 3 { 2 } else { 1 };
    let por_linha = botoes.len().div_ceil(linhas).max(1);
    let gap = 8.0;
    let bw = ((r - l) - gap * (por_linha as f32 - 1.0)) / por_linha as f32;
    for (i, (rot, primario)) in botoes.iter().enumerate() {
        let (lin, colu) = (i / por_linha, i % por_linha);
        let x = l + colu as f32 * (bw + gap);
        let y = caixa.bottom + 8.0 + lin as f32 * 34.0;
        let rr_ = rf(x, y, x + bw, y + 28.0);
        let hov = hover(HitId::PedidoBtn, i as i32);
        if *primario {
            br.SetColor(&tinta(&col(cor.r, cor.g, cor.b, if hov { 1.0 } else { 0.88 })));
            dc.FillRoundedRectangle(&comum::rr(rr_, 14.0, 14.0), br);
            text(dc, br, rot, &fonte_c(12.5), rr_, col(0.08, 0.08, 0.09, 1.0));
        } else {
            chip(dc, br, rr_, 14.0, if hov { 1.0 } else { 0.0 });
            text(dc, br, rot, &fonte_c(12.5), rr_, WHITE);
        }
        add_hit(HitId::PedidoBtn, rr_, i as i32);
    }
}

fn pedido_exemplo(modo: &str) {
    let (ferramenta, entrada, sug) = match modo {
        "pedido-pergunta" => (
            "AskUserQuestion",
            serde_json::json!({ "questions": [{ "question": "Notch nên cho sếp duyệt cái gì?", "header": "Duyệt", "multiSelect": false, "options": [{ "label": "Quyền chạy lệnh", "description": "" }, { "label": "Câu hỏi", "description": "" }, { "label": "Kế hoạch", "description": "" }, { "label": "Tất cả", "description": "" }] }] }),
            serde_json::Value::Null,
        ),
        "pedido-plano" => ("ExitPlanMode", serde_json::json!({ "plan": "# Thêm duyệt quyền Claude trên notch\n..." }), serde_json::Value::Null),
        _ => ("Bash", serde_json::json!({ "command": "npm run build && git push origin feat/notch-approve", "description": "Build and push" }), serde_json::json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm run build" }], "behavior": "allow", "destination": "localSettings" }])),
    };
    let linha = serde_json::json!({ "tool_name": ferramenta, "tool_input": entrada, "permission_suggestions": sug, "cwd": "C:\\Minh Spark\\WacOS" }).to_string();
    *PEDIDO_FOTO.get() = pedido_de_json(&linha);
}

#[cfg(test)]
mod request_click_tests {
    use super::*;

    #[test]
    fn peek_only_accepts_request_buttons() {
        assert!(accepts_press(Mode::Peek, HitId::PedidoBtn));
        assert!(!accepts_press(Mode::Peek, HitId::Play));
        assert!(!accepts_press(Mode::Idle, HitId::PedidoBtn));
        assert!(accepts_press(Mode::Open, HitId::Play));
        assert!(accepts_press(Mode::Ia, HitId::IaX));
    }

    #[test]
    fn peek_answers_only_the_question_and_button_pressed() {
        let p = pedido_de_json(r#"{"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Ready?","options":[{"label":"Approve"},{"label":"Revise"}]}]}}"#).unwrap();
        let key = (p.id, p.pergunta);
        assert!(!request_matches(&p, Some(key), -1));
        assert!(!request_matches(&p, Some(key), 2));
        assert!(!request_matches(&p, Some((key.0, 1)), 0));
        let (tx, rx) = std::sync::mpsc::channel();
        PEDIDOS.lock().unwrap().push(PedidoVivo { p, tx });
        s().mode = Mode::Peek;
        s().running = true;
        add_hit(HitId::PedidoBtn, rf(10.0, 10.0, 90.0, 40.0), 0);
        add_hit(HitId::PedidoBtn, rf(100.0, 10.0, 180.0, 40.0), 1);
        let mouse = |event, x: isize| unsafe {
            proc_(HWND::default(), event, WPARAM(0), LPARAM((25 << 16) | x));
        };
        s().visible_request = Some((key.0 + 1, 0));
        mouse(WM_LBUTTONDOWN, 50);
        s().visible_request = Some(key);
        mouse(WM_LBUTTONUP, 50);
        mouse(WM_LBUTTONDOWN, 50);
        mouse(WM_LBUTTONUP, 140);
        assert!(rx.try_recv().is_err());
        for (x, label) in [(50, "Approve"), (140, "Revise")] {
            mouse(WM_LBUTTONDOWN, x);
            mouse(WM_LBUTTONUP, x);
            let response: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(response["decision"]["updatedInput"]["answers"]["Ready?"], label);
        }
        PEDIDOS.lock().unwrap().clear();
        s().hits.clear();
        s().visible_request = None;
        s().mode = Mode::Hidden;
        s().running = false;
    }
}
