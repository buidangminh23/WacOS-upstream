const PAG_W: f32 = 560.0;
const PAG_H: f32 = 206.0;
const PAG_N: usize = 4;
const PAG_TOPO: f32 = 40.0;
const PAG_SYM: [&str; PAG_N] = ["paperclip", "music.note", "calendar", "sparkles"];
const PAG_NOME: [&str; PAG_N] = ["Transferência", "Música", "Agenda", "IA"];
const PAG_CARTOES: usize = 4;
const PAG_AZUL: Cor = Cor { r: 0.04, g: 0.52, b: 1.0, a: 1.0 };

struct Paginas {
    atual: usize,
    at: f64,
    dir: f32,
    filtro: usize,
    acordado: bool,
    sessions: bool,
    previews: bool,
    first_session: usize,
    session_count: usize,
    session_links: [Option<String>; 2],
    wardrobe: bool,
    wardrobe_page: usize,
    duel_since: Option<f64>,
    duel_index: usize,
    suit_choice: Option<usize>,
    suit_since: Option<i64>,
}
static PAG: Global<Paginas> = Global::new(Paginas {
    atual: 1,
    at: 0.0,
    dir: 0.0,
    filtro: 0,
    acordado: false,
    sessions: true,
    previews: true,
    first_session: 0,
    session_count: 0,
    session_links: [None, None],
    wardrobe: false,
    wardrobe_page: 0,
    duel_since: None,
    duel_index: 0,
    suit_choice: None,
    suit_since: None,
});
fn pag() -> &'static mut Paginas {
    PAG.get()
}

fn pag_ir(i: usize) {
    let p = pag();
    let i = i.min(PAG_N - 1);
    if i == p.atual {
        return;
    }
    p.dir = if i > p.atual { 1.0 } else { -1.0 };
    p.wardrobe = false;
    p.atual = i;
    p.first_session = 0;
    p.at = if anim::reduce_motion() { -1e9 } else { anim::now() };
    s().clip_top = 0;
    start_frames();
}

fn pag_passo(d: i32) {
    let p = pag();
    let i = (p.atual as i32 + d).rem_euclid(PAG_N as i32) as usize;
    pag_ir(i);
}

fn pag_acordado(on: bool) {
    use comum::windows::Win32::System::Power::*;
    pag().acordado = on;
    unsafe {
        let _ = SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
    }
}

fn pag_tamanho() -> Size {
    let h = PAG_H + if pag().atual == 1 { letra_h() } else { 0.0 };
    if !notch() {
        let r = if liquid::golden() { 30.0 } else if liquid::leopard() { 12.0 } else { 28.0 };
        sz(PAG_W, h, r, r)
    } else if liquid::leopard() {
        sz(PAG_W, h, 0.0, 10.0)
    } else {
        sz(PAG_W + 38.0, h, 19.0, 28.0)
    }
}

fn pag_quebra(tam: f32) -> IDWriteTextFormat {
    static F: Global<Option<HashMap<u32, IDWriteTextFormat>>> = Global::new(None);
    let m = F.get().get_or_insert_with(HashMap::new);
    m.entry((tam * 10.0) as u32)
        .or_insert_with(|| {
            let f = fmt(tam, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false);
            unsafe {
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            }
            f
        })
        .clone()
}

#[derive(Clone, Copy, PartialEq)]
enum TipoClip {
    Texto,
    Link,
    Arquivos,
    Cor,
    Codigo,
}
fn pag_tipo(t: &str) -> TipoClip {
    let u = t.trim();
    if u.starts_with(CLIP_ARQS) {
        TipoClip::Arquivos
    } else if u.starts_with("http://") || u.starts_with("https://") || u.starts_with("www.") {
        TipoClip::Link
    } else if pag_cor(u).is_some() {
        TipoClip::Cor
    } else if u.contains('{') || u.contains(";\n") || u.contains("fn ") || u.contains("=>") || u.starts_with("$ ") {
        TipoClip::Codigo
    } else {
        TipoClip::Texto
    }
}
fn pag_cor(u: &str) -> Option<Cor> {
    let h = u.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(col(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0))
}

unsafe fn pag_capsula(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, r: RectF, a: f32) {
    br.SetColor(&tinta(&col(1.0, 1.0, 1.0, a)));
    let k = (r.bottom - r.top) / 2.0;
    dc.FillRoundedRectangle(&comum::rr(r, k, k), br);
}

unsafe fn pag_orbe(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, cx: f32, cy: f32, nome: &str, ligado: bool, arg: i32) {
    let rad = 13.0;
    let quente = hover(HitId::PagOrbe, arg);
    br.SetColor(&tinta(&col(1.0, 1.0, 1.0, if ligado { 0.92 } else if quente { 0.18 } else { 0.10 })));
    dc.FillEllipse(&ell(pt(cx, cy), rad, rad), br);
    br.SetColor(&tinta(&col(1.0, 1.0, 1.0, if ligado { 0.0 } else { 0.18 })));
    dc.DrawEllipse(&ell(pt(cx, cy), rad, rad), br, 1.0, None);
    let c = if ligado { col(0.0, 0.0, 0.0, 1.0) } else { WHITE };
    sym(dc, br, nome, around(cx, cy, 13.0, 13.0), c);
    add_hit(HitId::PagOrbe, around(cx, cy, rad * 2.0, rad * 2.0), arg);
}

unsafe fn pag_topo(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    let p = pag();
    let f = fonts();
    let cy = b.top + PAG_TOPO / 2.0 + 4.0;
    pag_orbe(dc, br, b.left + 26.0, cy, "bolt.fill", p.acordado, 0);
    let seg_w = 34.0;
    let seg = rf(b.left + 48.0, cy - 13.0, b.left + 48.0 + seg_w * PAG_N as f32 + 6.0, cy + 13.0);
    pag_capsula(dc, br, seg, 0.08);
    let e = anim::ease_out(((anim::now() - p.at) / 220.0).clamp(0.0, 1.0) as f32);
    let alvo = p.atual as f32;
    let de = (alvo - p.dir).clamp(0.0, (PAG_N - 1) as f32);
    let pos = de + (alvo - de) * e;
    let sel = rf(seg.left + 3.0 + pos * seg_w, seg.top + 3.0, seg.left + 3.0 + pos * seg_w + seg_w, seg.bottom - 3.0);
    pag_capsula(dc, br, sel, 0.20);
    for i in 0..PAG_N {
        let x = seg.left + 3.0 + i as f32 * seg_w + seg_w / 2.0;
        let r = around(x, cy, seg_w, 24.0);
        let on = i == p.atual;
        let c = if on { WHITE } else if hover(HitId::PagAba, i as i32) { col(1.0, 1.0, 1.0, 0.85) } else { GRAY };
        sym(dc, br, PAG_SYM[i], around(x, cy, 13.0, 13.0), c);
        add_hit(HitId::PagAba, r, i as i32);
    }
    text(dc, br, &tr(PAG_NOME[p.atual]), &fonte_painel(13.0, DWRITE_FONT_WEIGHT_BOLD), rf(seg.right + 12.0, cy - 10.0, seg.right + 170.0, cy + 10.0), WHITE);
    if p.atual == 3 {
        session_controls(dc, br, b.right - 51.0, cy);
        pag_orbe(dc, br, b.right - 26.0, cy, "gearshape.fill", false, 1);
        return;
    }
    let l = comum::windows::Win32::System::SystemInformation::GetLocalTime();
    let data = format!("{} {} · {:02}:{:02}", comum::idioma::day_name(l.wDayOfWeek as i32, 1), l.wDay, l.wHour, l.wMinute);
    let dx = b.right - 52.0;
    let cap = rf(dx - 118.0, cy - 12.0, dx - 6.0, cy + 12.0);
    pag_capsula(dc, br, cap, 0.08);
    sym(dc, br, "calendar", around(cap.left + 14.0, cy, 11.0, 11.0), GRAY);
    text(dc, br, &data, &f.small, rf(cap.left + 25.0, cap.top, cap.right - 6.0, cap.bottom), WHITE);
    pag_orbe(dc, br, b.right - 26.0, cy, "gearshape.fill", false, 1);
    let _ = f;
}

unsafe fn pag_clip(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    let st = s();
    let p = pag();
    let f = fonts();
    let (l, r) = (b.left + 18.0, b.right - 18.0);
    const FILTROS: [&str; 4] = ["Tudo", "Links", "Texto", "Arquivos"];
    let mut x = l;
    for (i, nome) in FILTROS.iter().enumerate() {
        let t = tr(nome);
        let w = 22.0 + t.chars().count() as f32 * 6.4;
        let rr_ = rf(x, b.top, x + w, b.top + 22.0);
        pag_capsula(dc, br, rr_, if p.filtro == i { 0.92 } else if hover(HitId::PagFiltro, i as i32) { 0.16 } else { 0.08 });
        text(dc, br, &t, &f.small_c, rr_, if p.filtro == i { col(0.0, 0.0, 0.0, 1.0) } else { WHITE });
        add_hit(HitId::PagFiltro, rr_, i as i32);
        x = rr_.right + 6.0;
    }
    let idx: Vec<usize> = (0..st.clips.len())
        .filter(|&i| {
            let t = pag_tipo(&st.clips[i]);
            match p.filtro {
                1 => t == TipoClip::Link,
                2 => matches!(t, TipoClip::Texto | TipoClip::Codigo | TipoClip::Cor),
                3 => t == TipoClip::Arquivos,
                _ => true,
            }
        })
        .collect();
    let y0 = b.top + 32.0;
    if idx.is_empty() {
        sym(dc, br, "paperclip", around((l + r) / 2.0, y0 + 40.0, 22.0, 24.0), GRAY2);
        text(dc, br, &tr("O que você copiar aparece aqui"), &f.sub_c, rf(l, y0 + 62.0, r, y0 + 80.0), GRAY);
        return;
    }
    let n = idx.len();
    st.clip_top = st.clip_top.min(n.saturating_sub(PAG_CARTOES));
    let gap = 10.0;
    let cw = ((r - l) - gap * (PAG_CARTOES as f32 - 1.0)) / PAG_CARTOES as f32;
    let ch = (b.bottom - y0 - 6.0).min(118.0);
    for (k, &i) in idx.iter().skip(st.clip_top).take(PAG_CARTOES).enumerate() {
        let cx = l + k as f32 * (cw + gap);
        let card = rf(cx, y0, cx + cw, y0 + ch);
        let quente = hover(HitId::Clip, i as i32);
        br.SetColor(&tinta(&col(1.0, 1.0, 1.0, if quente { 0.13 } else { 0.07 })));
        dc.FillRoundedRectangle(&comum::rr(card, 12.0, 12.0), br);
        let raw = st.clips[i].clone();
        let tipo = pag_tipo(&raw);
        let (icone, rotulo) = match tipo {
            TipoClip::Link => ("link", tr("Link")),
            TipoClip::Arquivos => ("folder.fill", tr("Arquivos")),
            TipoClip::Cor => ("circle.lefthalf.filled", tr("Cor")),
            TipoClip::Codigo => ("chevron.right", tr("Código")),
            TipoClip::Texto => ("note.text", tr("Texto")),
        };
        let flash = st.flash_clip == i as i32 && anim::now() - st.flash_at < 1200.0;
        sym(dc, br, if flash { "checkmark" } else { icone }, around(card.left + 16.0, card.top + 16.0, 11.0, 11.0), if flash { GREEN } else { GRAY });
        text(dc, br, &if flash { tr("Copiado") } else { rotulo }, &f.small, rf(card.left + 28.0, card.top + 6.0, card.right - 8.0, card.top + 26.0), if flash { GREEN } else { GRAY });
        let corpo = rf(card.left + 10.0, card.top + 30.0, card.right - 10.0, card.bottom - 10.0);
        match tipo {
            TipoClip::Cor => {
                if let Some(c) = pag_cor(raw.trim()) {
                    br.SetColor(&tinta(&c));
                    dc.FillRoundedRectangle(&comum::rr(rf(corpo.left, corpo.top, corpo.right, corpo.bottom - 22.0), 8.0, 8.0), br);
                }
                text(dc, br, raw.trim(), &f.sub, rf(corpo.left, corpo.bottom - 18.0, corpo.right, corpo.bottom), WHITE);
            }
            TipoClip::Arquivos => {
                let nomes: Vec<String> = raw[1..].split('\n').map(|q| q.rsplit('\\').next().unwrap_or(q).to_string()).collect();
                let t = nomes.iter().take(4).cloned().collect::<Vec<_>>().join("\n");
                text(dc, br, &t, &pag_quebra(11.5), corpo, WHITE);
            }
            _ => {
                let t: String = raw.chars().take(160).map(|c| if c == '\t' { ' ' } else { c }).collect();
                let c = if tipo == TipoClip::Link { col(0.55, 0.75, 1.0, 1.0) } else { WHITE };
                text(dc, br, &t, &pag_quebra(if tipo == TipoClip::Codigo { 10.5 } else { 11.5 }), corpo, c);
            }
        }
        add_hit(HitId::Clip, card, i as i32);
    }
    if n > PAG_CARTOES {
        let t = format!("{}–{} / {}", st.clip_top + 1, (st.clip_top + PAG_CARTOES).min(n), n);
        text(dc, br, &t, &f.small_r, rf(r - 120.0, b.top, r, b.top + 22.0), GRAY);
    }
}

unsafe fn pag_agenda(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    let f = fonts();
    let ag = if crate::foto::exemplo() { pag_agenda_exemplo() } else { crate::assistente::agenda_ilha() };
    let (l, r) = (b.left + 18.0, b.right - 18.0);
    let meio = l + (r - l) * 0.56;
    let dw = (meio - l - 12.0) / 7.0;
    for (i, d) in ag.dias.iter().enumerate() {
        let cx = l + dw * (i as f32 + 0.5);
        let col_r = rf(cx - dw / 2.0 + 2.0, b.top, cx + dw / 2.0 - 2.0, b.top + 52.0);
        if d.hoje {
            br.SetColor(&tinta(&PAG_AZUL));
            dc.FillRoundedRectangle(&comum::rr(col_r, 10.0, 10.0), br);
        }
        let nome = comum::idioma::day_name(d.dow, 1);
        text(dc, br, &nome, &f.small_c, rf(col_r.left, col_r.top + 4.0, col_r.right, col_r.top + 20.0), if d.hoje { WHITE } else { GRAY });
        text(dc, br, &d.dia.to_string(), &fonte_c(15.0), rf(col_r.left, col_r.top + 20.0, col_r.right, col_r.top + 40.0), WHITE);
        if d.eventos > 0 {
            br.SetColor(&tinta(&if d.hoje { WHITE } else { PAG_AZUL }));
            dc.FillEllipse(&ell(pt(cx, col_r.top + 45.0), 2.2, 2.2), br);
        }
    }
    let y = b.top + 64.0;
    text(dc, br, &tr("A seguir"), &fonte_painel(11.0, DWRITE_FONT_WEIGHT_BOLD), rf(l, y, meio, y + 16.0), GRAY);
    if ag.proximos.is_empty() {
        text(dc, br, &tr("Nada na agenda"), &f.sub, rf(l, y + 20.0, meio, y + 38.0), GRAY2);
    }
    for (k, (q, t)) in ag.proximos.iter().enumerate() {
        let yy = y + 20.0 + k as f32 * 22.0;
        br.SetColor(&tinta(&PAG_AZUL));
        dc.FillRoundedRectangle(&comum::rr(rf(l, yy + 3.0, l + 3.0, yy + 17.0), 1.5, 1.5), br);
        text(dc, br, q, &f.small, rf(l + 10.0, yy, l + 66.0, yy + 20.0), GRAY);
        text(dc, br, t, &f.sub, rf(l + 66.0, yy, meio - 8.0, yy + 20.0), WHITE);
    }
    let tl = meio + 14.0;
    br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.07)));
    dc.FillRoundedRectangle(&comum::rr(rf(meio, b.top, r, b.bottom - 6.0), 12.0, 12.0), br);
    text(dc, br, &tr("Tarefas"), &fonte_painel(11.0, DWRITE_FONT_WEIGHT_BOLD), rf(tl, b.top + 8.0, r - 10.0, b.top + 24.0), GRAY);
    let tarefas: Vec<(usize, String, bool)> = if crate::foto::exemplo() {
        vec![(0, "Gửi báo giá T&L".into(), false), (1, "Ký hợp đồng VIHOCE".into(), false), (2, "Kiểm tra máy in tầng 2".into(), true), (3, "Nộp bài COS30045".into(), false)]
    } else {
        crate::assistente::dados().tarefas.iter().enumerate().filter(|(_, t)| !t.feita).take(4).map(|(i, t)| (i, t.texto.clone(), t.feita)).collect()
    };
    if tarefas.is_empty() {
        text(dc, br, &tr("Nenhuma tarefa"), &f.sub, rf(tl, b.top + 30.0, r - 10.0, b.top + 48.0), GRAY2);
    }
    for (k, (i, t, feita)) in tarefas.iter().take(4).enumerate() {
        let yy = b.top + 30.0 + k as f32 * 26.0;
        let cb = around(tl + 8.0, yy + 9.0, 14.0, 14.0);
        br.SetColor(&tinta(&if *feita { PAG_AZUL } else { col(1.0, 1.0, 1.0, 0.45) }));
        if *feita {
            dc.FillEllipse(&ell(pt(tl + 8.0, yy + 9.0), 7.0, 7.0), br);
            sym(dc, br, "checkmark", around(tl + 8.0, yy + 9.0, 8.0, 8.0), WHITE);
        } else {
            dc.DrawEllipse(&ell(pt(tl + 8.0, yy + 9.0), 7.0, 7.0), br, 1.2, None);
        }
        text(dc, br, t, &f.sub, rf(tl + 22.0, yy, r - 10.0, yy + 18.0), if *feita { GRAY } else { WHITE });
        add_hit(HitId::PagTarefa, rf(cb.left - 4.0, yy - 2.0, r - 10.0, yy + 20.0), *i as i32);
    }
}

fn pag_agenda_exemplo() -> crate::assistente::AgendaIlha {
    use crate::assistente::{AgendaIlha, DiaIlha};
    let dias = (0..7).map(|i| DiaIlha { dow: (i + 1) % 7, dia: 14 + i, hoje: i == 3, eventos: [1, 0, 2, 3, 0, 1, 0][i as usize] }).collect();
    let proximos = vec![("20:30".into(), "Họp nhóm COS10026".into()), ("18 09:00".into(), "Giao máy cho Đông Anh".into()), ("19 14:00".into(), "Gọi khách hàng Thịnh Long".into())];
    AgendaIlha { dias, proximos }
}

struct PagProv {
    nome: String,
    linhas: Vec<(String, f64, String)>,
}
struct PagSessao {
    titulo: String,
    sub: String,
    quando: String,
}

fn pag_ia_dados() -> (Vec<PagProv>, Vec<PagSessao>) {
    if crate::foto::exemplo() {
        let prov = vec![
            PagProv { nome: "Claude".into(), linhas: vec![("5h".into(), 0.42, "2:10".into()), (tr("Semana"), 0.63, "3d".into())] },
            PagProv { nome: "Codex".into(), linhas: vec![("5h".into(), 0.18, "4:02".into()), (tr("Semana"), 0.86, "1d".into())] },
        ];
        let ses = vec![
            PagSessao { titulo: "Notch tương tự OneNotch".into(), sub: "WacOS · Fable".into(), quando: tr("agora") },
            PagSessao { titulo: "Bảng kê tháng 12".into(), sub: "Receipt Tools · Codex".into(), quando: "4 min".into() },
            PagSessao { titulo: "Badge npm 30 ngày".into(), sub: "codex-mcp-bridge".into(), quando: "21 min".into() },
        ];
        return (prov, ses);
    }
    let mut prov = Vec::new();
    let mut ses = Vec::new();
    if let Some(r) = crate::ia_uso::notch_summary() {
        for p in [&r.claude, &r.codex].into_iter().flatten() {
            let linhas = p
                .limites
                .iter()
                .take(2)
                .map(|li| {
                    let falta = if li.zera_em > 0 { crate::ia_uso::tempo((li.zera_em - r.agora).max(0)) } else { String::new() };
                    (li.nome(), (li.usado / 100.0).clamp(0.0, 1.0), falta)
                })
                .collect();
            prov.push(PagProv { nome: p.nome.to_string(), linhas });
        }
        for x in r.sessoes.iter().take(3) {
            let modelo = x.modelo.as_deref().map(crate::ia_uso::nome_do_modelo).unwrap_or_default();
            let sub = if modelo.is_empty() { x.projeto.clone() } else { format!("{} · {}", x.projeto, modelo) };
            ses.push(PagSessao { titulo: x.titulo.clone(), sub, quando: crate::ia_uso::tempo((r.agora - x.ultimo).max(0)) });
        }
    }
    (prov, ses)
}

unsafe fn pag_ia(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    let f = fonts();
    let (l, r) = (b.left + 18.0, b.right - 18.0);
    let (prov, ses) = pag_ia_dados();
    if prov.is_empty() && ses.is_empty() && s().cl.vivas.is_empty() {
        sym(dc, br, "sparkles", around((l + r) / 2.0, b.top + 36.0, 22.0, 22.0), GRAY2);
        text(dc, br, &tr("Ligue o uso de IA nos Ajustes para ver sessões e limites"), &f.sub_c, rf(l, b.top + 58.0, r, b.top + 76.0), GRAY);
        return;
    }
    let meio = l + (r - l) * 0.46;
    let mut y = b.top;
    for p in &prov {
        br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.07)));
        let alt = 26.0 + p.linhas.len() as f32 * 19.0 + 4.0;
        dc.FillRoundedRectangle(&comum::rr(rf(l, y, meio, y + alt), 12.0, 12.0), br);
        agent_logo(dc, br, p.nome.starts_with("Codex"), pt(l + 16.0, y + 13.0), 15.0);
        text(dc, br, &p.nome, &fonte_painel(12.0, DWRITE_FONT_WEIGHT_BOLD), rf(l + 28.0, y + 4.0, meio - 10.0, y + 22.0), WHITE);
        for (k, (rot, u, falta)) in p.linhas.iter().enumerate() {
            let yy = y + 32.0 + k as f32 * 19.0;
            text(dc, br, rot, &f.small, rf(l + 10.0, yy - 6.0, l + 62.0, yy + 8.0), GRAY);
            let trk = rf(l + 64.0, yy - 2.5, meio - 70.0, yy + 2.5);
            br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.14)));
            dc.FillRoundedRectangle(&comum::rr(trk, 2.5, 2.5), br);
            let c = if *u >= 0.9 { col(1.0, 0.36, 0.33, 1.0) } else if *u >= 0.7 { col(1.0, 0.78, 0.22, 1.0) } else { col(0.30, 0.82, 0.45, 1.0) };
            br.SetColor(&tinta(&c));
            dc.FillRoundedRectangle(&comum::rr(rf(trk.left, trk.top, trk.left + (trk.right - trk.left) * *u as f32, trk.bottom), 2.5, 2.5), br);
            let t = format!("{}%", (u * 100.0).round() as i32);
            text(dc, br, &t, &f.small_r, rf(meio - 68.0, yy - 6.0, meio - 38.0, yy + 8.0), WHITE);
            text(dc, br, falta, &f.small_r, rf(meio - 38.0, yy - 6.0, meio - 8.0, yy + 8.0), GRAY);
        }
        y += alt + 6.0;
    }
    let sl = if prov.is_empty() { l } else { meio + 12.0 };
    text(dc, br, &tr("Sessões"), &fonte_painel(11.0, DWRITE_FONT_WEIGHT_BOLD), rf(sl, b.top, r, b.top + 16.0), GRAY);
    let vivos = agentes_linhas(dc, br, sl, r, b.top + 20.0, 3);
    for (k, x) in ses.iter().take(3 - vivos).enumerate() {
        let k = k + vivos;
        let yy = b.top + 20.0 + k as f32 * 40.0;
        let row = rf(sl, yy, r, yy + 36.0);
        br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.06)));
        dc.FillRoundedRectangle(&comum::rr(row, 10.0, 10.0), br);
        let viva = vivos == 0 && k == 0;
        br.SetColor(&tinta(&if viva { col(0.30, 0.82, 0.45, 1.0) } else { GRAY2 }));
        dc.FillEllipse(&ell(pt(row.left + 12.0, row.top + 18.0), 3.0, 3.0), br);
        text(dc, br, &x.titulo, &f.sub, rf(row.left + 22.0, row.top + 3.0, row.right - 52.0, row.top + 19.0), WHITE);
        text(dc, br, &x.sub, &f.small, rf(row.left + 22.0, row.top + 18.0, row.right - 8.0, row.top + 33.0), GRAY);
        text(dc, br, &x.quando, &f.small_r, rf(row.right - 52.0, row.top + 3.0, row.right - 10.0, row.top + 19.0), GRAY);
    }
}

fn fonte_c(tam: f32) -> IDWriteTextFormat {
    static F: Global<Option<HashMap<u32, IDWriteTextFormat>>> = Global::new(None);
    let m = F.get().get_or_insert_with(HashMap::new);
    m.entry((tam * 10.0) as u32).or_insert_with(|| fmt(tam, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, false)).clone()
}

unsafe fn pag_corpo(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    match pag().atual {
        0 => pag_clip(dc, br, b),
        1 => {
            let h = MEDIO_H + letra_h();
            draw_medio_home(dc, br, rf(b.left, b.top - 14.0, b.right, b.top - 14.0 + h));
        }
        2 => pag_agenda(dc, br, b),
        3 if pag().wardrobe => wardrobe_grid(dc, br, rf(b.left, b.top - 10.0, b.right, b.bottom)),
        3 if pag().sessions => session_list(dc, br, rf(b.left, b.top - 10.0, b.right, b.bottom)),
        _ => pag_ia(dc, br, b),
    }
}

unsafe fn draw_paginas(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF, t: f64) {
    let p = pag();
    let mut old = Default::default();
    dc.GetTransform(&mut old);
    let eh = anim::ease_out(((t - 30.0) / 170.0).clamp(0.0, 1.0) as f32);
    if eh < 1.0 {
        layer_op(dc, eh, None, None, INF);
    }
    pag_topo(dc, br, b);
    if eh < 1.0 {
        dc.PopLayer();
    }
    let corpo = rf(b.left, b.top + PAG_TOPO + 12.0, b.right, b.bottom - 8.0);
    let eb = anim::ease_out(((t - 70.0) / 230.0).clamp(0.0, 1.0) as f32);
    let ep = anim::ease_out(((anim::now() - p.at) / 260.0).clamp(0.0, 1.0) as f32);
    let e = eb.min(ep);
    if e < 1.0 {
        let k = 0.97 + 0.03 * eb;
        let c = pt((b.left + b.right) / 2.0, corpo.top);
        dc.SetTransform(&mat::mul(&mat::mul(&mat::scale(k, k, c.x, c.y), &mat::trans(p.dir * (1.0 - ep) * 36.0, -(1.0 - eb) * 6.0)), &old));
        layer_op(dc, e, None, None, INF);
    }
    pag_corpo(dc, br, corpo);
    if e < 1.0 {
        dc.PopLayer();
        dc.SetTransform(&old);
    }
}

fn pag_clique(h: Hit) -> bool {
    match h.id {
        HitId::PagAba => pag_ir(h.arg as usize),
        HitId::PagSessions => session_action(h.arg),
        HitId::PagFiltro => {
            pag().filtro = h.arg as usize;
            s().clip_top = 0;
            start_frames();
        }
        HitId::PagOrbe => {
            if h.arg == 0 {
                pag_acordado(!pag().acordado);
                start_frames();
            } else {
                return false;
            }
        }
        HitId::PagTarefa => {
            let d = crate::assistente::dados();
            if let Some(t) = d.tarefas.get_mut(h.arg as usize) {
                t.feita = !t.feita;
                crate::assistente::salva();
            }
            start_frames();
        }
        _ => return false,
    }
    true
}

fn pag_roda(d: i32, horizontal: bool) -> bool {
    let st = s();
    if st.mode != Mode::Open || !ia().paginas {
        return false;
    }
    if d == 0 {
        return true;
    }
    if !horizontal && pag().atual == 3 && pag().wardrobe {
        wardrobe_step(-d.signum());
        return true;
    }
    if !horizontal && pag().atual == 3 && pag().sessions && pag().session_count > 2 {
        session_scroll(-d);
        return true;
    }
    if !horizontal && pag().atual == 0 && st.clips.len() > PAG_CARTOES {
        let top = (st.clip_top as i32 - d).clamp(0, (st.clips.len() - PAG_CARTOES) as i32) as usize;
        if top != st.clip_top {
            st.clip_top = top;
            start_frames();
        }
        return true;
    }
    pag_passo(if d < 0 { 1 } else { -1 });
    true
}
