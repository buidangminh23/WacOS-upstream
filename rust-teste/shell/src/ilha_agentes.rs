const CODEX_COR: Cor = Cor { r: 0.94, g: 0.95, b: 0.97, a: 1.0 };
const PEEK_CLAUDE: u16 = 0xC1AD;
const PEEK_CODEX: u16 = 0xC0DE;
static FIM_VISTO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Gesto {
    Parado,
    Trabalha,
    Pula,
    Espia,
}

fn agente_cor(codex: bool) -> Cor {
    if codex { CODEX_COR } else { CLAUDE_COR }
}

fn agente_hash(id: &str) -> f64 {
    id.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as f64 % 997.0 / 997.0 * 3.0
}

fn agente_largura(codex: bool, p: f32) -> f32 {
    if codex { 15.0 * p } else { 16.0 * p }
}

unsafe fn agente_fila(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, x0: f32, y: f32, p: f32, h: f32, a: i32, b: i32, furos: &[i32]) {
    let mut ini = a;
    let mut c = a;
    while c <= b + 1 {
        if c > b || furos.contains(&c) {
            if c > ini {
                let l = x0 + ini as f32 * p;
                dc.FillRectangle(&rf(l, y, x0 + c as f32 * p, y + h), br);
            }
            ini = c + 1;
        }
        c += 1;
    }
}

unsafe fn agente_mascote(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, codex: bool, cx: f32, base: f32, p: f32, g: Gesto, t: Option<f64>, fase: f64) {
    use std::f64::consts::PI;
    let ts = t.map(|v| v / 1000.0 + fase).unwrap_or(0.0);
    let anda = t.is_some();
    let piscando = anda && (ts % 3.4) < 0.13;
    let mut dy = 0.0f32;
    let mut perna = 0i32;
    let mut olhar = 0i32;
    let mut no_ar = false;
    let (mut sx, mut sy) = (1.0f32, 1.0f32);
    let mut pulo_u = -1.0f32;
    match g {
        Gesto::Trabalha if anda => {
            let k = (ts * 6.0).floor() as i64;
            perna = if k % 2 == 0 { 1 } else { 2 };
            let b = (ts * 6.0 * PI).sin().abs() as f32;
            dy = -b * p * 0.9;
            sy = 0.95 + 0.07 * b;
            sx = 1.0 + 0.04 * (1.0 - b);
        }
        Gesto::Pula if anda => {
            let u = ((ts % 1.1) / 1.1) as f32;
            pulo_u = u;
            if u < 0.14 {
                let q = (u / 0.14 * std::f32::consts::PI).sin();
                sx = 1.0 + 0.16 * q;
                sy = 1.0 - 0.16 * q;
            } else {
                let v = (u - 0.14) / 0.86;
                let h = 4.0 * v * (1.0 - v);
                dy = -h * p * 6.0;
                no_ar = h > 0.2;
                sx = 1.0 - 0.07 * h;
                sy = 1.0 + 0.09 * h;
            }
        }
        Gesto::Espia if anda => {
            let v = (ts * 0.9).sin();
            olhar = if v > 0.45 { 1 } else if v < -0.45 { -1 } else { 0 };
            sy = 1.0 + 0.025 * ((ts * 2.2).sin() as f32);
        }
        _ => {}
    }
    let mut old = Default::default();
    dc.GetTransform(&mut old);
    dc.SetTransform(&mat::mul(&mat::scale(sx, sy, cx, base), &old));
    br.SetColor(&tinta(&agente_cor(codex)));
    let aa = dc.GetAntialiasMode();
    dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
    let topo;
    if codex {
        let x0 = cx - 7.5 * p;
        let y0 = base - 9.0 * p + dy;
        topo = y0;
        let fila = |r: i32, a: i32, b: i32, f: &[i32]| agente_fila(dc, br, x0, y0 + r as f32 * p, p, p, a, b, f);
        fila(0, 4, 8, &[]);
        fila(1, 3, 10, &[]);
        fila(2, 2, 12, &[]);
        let fx = 4 + olhar;
        let cursor_on = !anda || g != Gesto::Trabalha || (ts * 2.4).floor() as i64 % 2 == 0;
        if piscando {
            fila(3, 1, 13, &[]);
            fila(4, 1, 13, &[fx, fx + 1]);
            fila(5, 1, 13, &[]);
        } else {
            fila(3, 1, 13, &[fx]);
            fila(4, 1, 13, &[fx + 1]);
            let mut f5 = vec![fx];
            if cursor_on {
                f5.extend([fx + 3, fx + 4, fx + 5]);
            }
            fila(5, 1, 13, &f5);
        }
        fila(6, 1, 13, &[]);
        fila(7, 2, 12, &[]);
        for (a, b, grupo) in [(4, 5, 1), (9, 10, 2)] {
            let alto = if no_ar || perna == grupo { 0.5 } else { 1.0 };
            agente_fila(dc, br, x0, y0 + 8.0 * p, p, p * alto, a, b, &[]);
        }
    } else {
        let x0 = cx - 8.0 * p;
        let hh = 2.0 * p;
        let y0 = base - 10.0 * p + dy;
        topo = y0;
        let fila = |r: i32, a: i32, b: i32, f: &[i32]| agente_fila(dc, br, x0 - p, y0 + r as f32 * hh, p, hh, a, b, f);
        fila(0, 3, 14, &[]);
        if piscando {
            fila(1, 3, 14, &[]);
        } else {
            fila(1, 3, 14, &[5 + olhar, 12 + olhar]);
        }
        if no_ar {
            fila(2, 3, 14, &[]);
            agente_fila(dc, br, x0 - p, y0 + hh * 0.5, p, hh, 1, 2, &[]);
            agente_fila(dc, br, x0 - p, y0 + hh * 0.5, p, hh, 15, 16, &[]);
        } else {
            fila(2, 1, 16, &[]);
        }
        fila(3, 3, 14, &[]);
        for (c, grupo) in [(4, 1), (6, 2), (11, 1), (13, 2)] {
            let alto = if no_ar || perna == grupo { 0.5 } else { 1.0 };
            agente_fila(dc, br, x0 - p, y0 + 4.0 * hh, p, hh * alto, c, c, &[]);
        }
    }
    dc.SetAntialiasMode(aa);
    dc.SetTransform(&old);
    if anda && p >= 1.45 {
        agente_enfeite(dc, br, codex, cx, topo, base, p, g, ts, pulo_u);
    }
}

unsafe fn agente_enfeite(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, codex: bool, cx: f32, topo: f32, base: f32, p: f32, g: Gesto, ts: f64, pulo_u: f32) {
    let cor = agente_cor(codex);
    match g {
        Gesto::Trabalha => {
            for i in 0..3 {
                let fase_ = ((ts * 2.0 - i as f64 * 0.22).rem_euclid(1.0)) as f32;
                let a = (fase_ * std::f32::consts::PI).sin().max(0.0);
                br.SetColor(&tinta(&col(cor.r, cor.g, cor.b, 0.25 + 0.75 * a)));
                let x = cx + (i as f32 - 1.0) * p * 2.6;
                dc.FillRectangle(&rf(x - p * 0.6, topo - p * 2.6 - a * p, x + p * 0.6, topo - p * 1.4 - a * p), br);
            }
        }
        Gesto::Pula if pulo_u >= 0.0 => {
            const CORES: [Cor; 4] = [Cor { r: 1.0, g: 0.78, b: 0.22, a: 1.0 }, Cor { r: 0.30, g: 0.82, b: 0.45, a: 1.0 }, Cor { r: 0.04, g: 0.52, b: 1.0, a: 1.0 }, Cor { r: 1.0, g: 0.36, b: 0.53, a: 1.0 }];
            let e = pulo_u;
            let alpha = (1.0 - e).clamp(0.0, 1.0);
            for i in 0..10 {
                let ang = -std::f32::consts::PI * (0.12 + 0.76 * i as f32 / 9.0);
                let v = p * (12.0 + (i % 3) as f32 * 4.0);
                let x = cx + ang.cos() * v * e;
                let y = base - 9.0 * p + ang.sin() * v * e + 10.0 * p * e * e;
                let c = CORES[i % 4];
                br.SetColor(&tinta(&col(c.r, c.g, c.b, alpha)));
                dc.FillRectangle(&rf(x - p * 0.9, y - p * 0.9, x + p * 0.9, y + p * 0.9), br);
            }
        }
        Gesto::Espia => {
            let f = fonts();
            let dyq = ((ts * 2.0).sin() as f32) * p;
            text(dc, br, "?", &f.small, rf(cx + 5.0 * p, topo - 4.0 * p + dyq, cx + 12.0 * p, topo + 2.0 * p + dyq), col(cor.r, cor.g, cor.b, 0.85));
        }
        _ => {}
    }
}

unsafe fn agente_brilho(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, s_: &str, tf: &IDWriteTextFormat, r: RectF, cor: Cor, t: Option<f64>) {
    text(dc, br, s_, tf, r, col(cor.r, cor.g, cor.b, cor.a * 0.55));
    let Some(t) = t else {
        text(dc, br, s_, tf, r, cor);
        return;
    };
    let w = (r.right - r.left).max(1.0);
    let u = ((t / 1600.0) % 1.0) as f32;
    let cx = r.left - w * 0.4 + u * w * 1.8;
    let banda = w * 0.35;
    let Some(g) = degrade(dc, pt(cx - banda, r.top), pt(cx + banda, r.top), &[(0.0, col(1.0, 1.0, 1.0, 0.0)), (0.5, col(1.0, 1.0, 1.0, 1.0)), (1.0, col(1.0, 1.0, 1.0, 0.0))]) else { return };
    layer_op(dc, 1.0, None, g.cast().ok(), r);
    text(dc, br, s_, tf, r, col((cor.r + 1.0) / 2.0, (cor.g + 1.0) / 2.0, (cor.b + 1.0) / 2.0, 1.0));
    dc.PopLayer();
}

fn agentes_vivos() -> Vec<crate::ilha_claude::Viva> {
    let st = s();
    if !st.claude_on {
        return Vec::new();
    }
    st.cl.vivas.clone()
}

fn agentes_anima() -> bool {
    let st = s();
    if !st.shown || !st.claude_on {
        return false;
    }
    if st.mode == Mode::Peek {
        return matches!(st.peek.glyph, PEEK_CLAUDE | PEEK_CODEX);
    }
    st.mode == Mode::Open && ia().paginas && pag().atual == 3 && !st.cl.vivas.is_empty()
}

fn agentes_fim_chegou() {
    let st = s();
    let seq = st.cl.fim_seq;
    let visto = FIM_VISTO.swap(seq, Ordering::Relaxed);
    if seq <= visto || !st.claude_on {
        return;
    }
    let Some(v) = st.cl.fim.clone() else { return };
    let agora = claude_agora_ms();
    let mut sub = v.nome.clone();
    if !v.projeto.is_empty() && v.projeto != v.nome {
        if !sub.is_empty() {
            sub.push_str(" · ");
        }
        sub.push_str(&v.projeto);
    }
    if v.desde_ms > 0 {
        if !sub.is_empty() {
            sub.push_str(" · ");
        }
        sub.push_str(&claude_dur(agora - v.desde_ms));
    }
    let (titulo, glyph) = if v.codex { (tr("Codex terminou"), PEEK_CODEX) } else { (tr("Claude terminou"), PEEK_CLAUDE) };
    show_peek(Peek { title: titulo, sub, glyph, color: agente_cor(v.codex), ..Default::default() }, 6000);
}

unsafe fn agente_peek_icone(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, c: Ponto, glyph: u16) {
    let codex = glyph == PEEK_CODEX;
    agente_mascote(dc, br, codex, c.x, c.y + 8.0, if codex { 1.5 } else { 1.5 }, Gesto::Pula, claude_tempo(), 0.0);
}

unsafe fn agentes_fechada(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, wing_l: f32, wing_r: f32, cy: f32, closed_h: f32) {
    let st = s();
    let f = fonts();
    let vivas = agentes_vivos();
    let t = claude_tempo();
    let p = (closed_h * 0.064).clamp(1.0, 1.5);
    let base = cy + 5.0 * p;
    let mut x = wing_l + 7.0;
    let mut tipos: Vec<&crate::ilha_claude::Viva> = Vec::new();
    for v in &vivas {
        if !tipos.iter().any(|o| o.codex == v.codex) {
            tipos.push(v);
        }
    }
    if tipos.is_empty() {
        draw_claude_fechada(dc, br, wing_l, wing_r, cy, closed_h);
        return;
    }
    for v in &tipos {
        let w = agente_largura(v.codex, p);
        agente_mascote(dc, br, v.codex, x + w / 2.0, base, p, Gesto::Trabalha, t, agente_hash(&v.id));
        x += w + 4.0;
    }
    if vivas.len() > tipos.len() {
        text(dc, br, &format!("×{}", vivas.len()), &f.small, rf(x, cy - 7.0, x + 24.0, cy + 7.0), GRAY);
    }
    let agora = claude_agora_ms();
    let desde = vivas.iter().map(|v| v.desde_ms).filter(|d| *d > 0).min().unwrap_or(0);
    let rotulo = if desde > 0 { claude_dur(agora - desde) } else { tr("Trabalhando") };
    let cor = if tipos.len() == 1 { agente_cor(tipos[0].codex) } else { WHITE };
    agente_brilho(dc, br, &rotulo, &f.wing_r, rf(wing_r - 60.0, cy - 8.0, wing_r, cy + 8.0), cor, t);
    let _ = st;
}

unsafe fn agentes_linhas(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, l: f32, r: f32, y: f32, max: usize) -> usize {
    let f = fonts();
    let vivas = agentes_vivos();
    let t = claude_tempo();
    let agora = claude_agora_ms();
    for (k, v) in vivas.iter().take(max).enumerate() {
        let yy = y + k as f32 * 40.0;
        let row = rf(l, yy, r, yy + 36.0);
        let cor = agente_cor(v.codex);
        br.SetColor(&tinta(&col(cor.r, cor.g, cor.b, 0.12)));
        dc.FillRoundedRectangle(&comum::rr(row, 10.0, 10.0), br);
        let p = 1.5;
        agente_mascote(dc, br, v.codex, row.left + 17.0, row.top + 26.0, p, Gesto::Trabalha, t, agente_hash(&v.id));
        let titulo = if v.nome.is_empty() { v.projeto.clone() } else { v.nome.clone() };
        text(dc, br, &titulo, &f.sub, rf(row.left + 36.0, row.top + 3.0, row.right - 56.0, row.top + 19.0), WHITE);
        let quem = if v.codex { "Codex" } else { "Claude" };
        let sub = if v.projeto.is_empty() || v.projeto == titulo { format!("{quem} · {}", tr("Trabalhando")) } else { format!("{quem} · {}", v.projeto) };
        agente_brilho(dc, br, &sub, &f.small, rf(row.left + 36.0, row.top + 18.0, row.right - 8.0, row.top + 33.0), cor, t);
        if v.desde_ms > 0 {
            text(dc, br, &claude_dur(agora - v.desde_ms), &f.small_r, rf(row.right - 56.0, row.top + 3.0, row.right - 10.0, row.top + 19.0), cor);
        }
    }
    vivas.len().min(max)
}
