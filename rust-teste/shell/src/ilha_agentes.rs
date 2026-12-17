const CODEX_COR: Cor = Cor { r: 0.94, g: 0.95, b: 0.97, a: 1.0 };
const PEEK_CLAUDE: u16 = 0xC1AD;
const PEEK_CODEX: u16 = 0xC0DE;
static FIM_VISTO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Gesto {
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
    if codex { 13.0 * p } else { 16.0 * p }
}

unsafe fn codex_logo(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, center: Ponto, size: f32) {
    let unit = size / 16.0;
    let point = |x: f32, y: f32| pt(center.x + x * unit, center.y + y * unit);
    let blue = degrade(dc, point(-1.0, -8.0), point(1.0, 8.0), &[
        (0.0, agent_color(0xc4c5ff, 1.0)),
        (0.52, agent_color(0x89a5ff, 1.0)),
        (1.0, agent_color(0x475bf3, 1.0)),
    ]);
    br.SetColor(&agent_color(0x899eff, 1.0));
    for (x, y, r) in [(-1.1, -3.7, 4.15), (2.9, -2.85, 4.0), (3.45, 1.6, 4.3),
        (0.6, 3.65, 4.2), (-3.1, 2.8, 3.9), (-3.65, -1.1, 4.3), (0.0, 0.0, 6.6)] {
        let bubble = ell(point(x, y), r * unit, r * unit);
        if let Some(fill) = &blue {
            dc.FillEllipse(&bubble, fill);
        } else {
            dc.FillEllipse(&bubble, br);
        }
    }
    br.SetColor(&agent_color(0x081335, 1.0));
    let style = redondo();
    for (x, y, x2, y2) in [(-3.65, -2.1, -2.0, 0.0), (-2.0, 0.0, -3.65, 2.1), (0.5, 2.1, 3.8, 2.1)] {
        dc.DrawLine(point(x, y), point(x2, y2), br, 1.25 * unit, style.as_ref());
    }
}

unsafe fn claude_logo_path(dc: &ID2D1DeviceContext) -> Option<ID2D1PathGeometry1> {
    let stream = SHCreateMemStream(Some(include_bytes!("../../../icones/menubar/claude.svg")))?;
    let svg = dc.cast::<ID2D1DeviceContext5>().ok()?.CreateSvgDocument(&stream, D2D_SIZE_F { width: 480.0, height: 480.0 }).ok()?;
    let child = svg.GetRoot().ok()?.GetFirstChild().ok()?;
    let path: ID2D1SvgPathData = child.GetAttributeValue(w!("d")).ok()?;
    path.CreatePathGeometry(D2D1_FILL_MODE_ALTERNATE).ok()
}

unsafe fn agent_logo(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, codex: bool, center: Ponto, size: f32) {
    if codex {
        codex_logo(dc, br, center, size);
        return;
    }
    static LOGOS: Global<Option<HashMap<usize, Option<ID2D1PathGeometry1>>>> = Global::new(None);
    let Ok(factory) = dc.GetFactory() else { return };
    let cache = LOGOS.get().get_or_insert_with(HashMap::new);
    let path = cache.entry(factory.as_raw() as usize).or_insert_with(|| claude_logo_path(dc));
    let Some(path) = path.as_ref() else {
        claude_spark(dc, br, center, size / 2.0, CLAUDE_COR, None);
        return;
    };
    let Ok(bounds) = path.GetBounds(None) else { return };
    let scale = size / (bounds.right - bounds.left).max(bounds.bottom - bounds.top).max(1.0);
    let x = center.x - (bounds.left + bounds.right) * 0.5 * scale;
    let y = center.y - (bounds.top + bounds.bottom) * 0.5 * scale;
    let mut old = mat::ident();
    dc.GetTransform(&mut old);
    let local = mat::mul(&mat::scale(scale, scale, 0.0, 0.0), &mat::trans(x, y));
    dc.SetTransform(&mat::mul(&local, &old));
    br.SetColor(&CLAUDE_COR);
    dc.FillGeometry(path, br, None);
    dc.SetTransform(&old);
}

fn agent_color(rgb: u32, alpha: f32) -> Cor {
    let component = |shift: u32| ((rgb >> shift) & 255) as f32 / 255.0;
    col(component(16), component(8), component(0), alpha)
}

#[derive(Default)]
struct AgentPose {
    lift: f32,
    squash: f32,
    stride: f32,
    wave: f32,
    gaze: f32,
    blink: f32,
    pulse: f32,
    typing: f32,
}

fn agent_pose(codex: bool, gesture: Gesto, seconds: Option<f64>) -> AgentPose {
    use std::f32::consts::{PI, TAU};
    let mut pose = AgentPose::default();
    let Some(time) = seconds else { return pose };
    let phase = |period: f64| (time.rem_euclid(period) / period) as f32 * TAU;
    let blink = (time + if codex { 1.2 } else { 0.0 }).rem_euclid(3.8);
    pose.blink = (1.0 - ((blink - 2.7) as f32 / 0.095).abs()).max(0.0);
    match gesture {
        Gesto::Trabalha if codex => {
            let hover = phase(1.85).sin();
            pose.lift = 0.18 + 0.56 * hover;
            pose.stride = phase(1.85).cos();
            pose.pulse = 0.5 + 0.5 * phase(1.1).sin();
            pose.gaze = 0.35 * phase(3.7).sin();
        }
        Gesto::Trabalha => {
            let cycle = time.rem_euclid(4.8) as f32;
            let open = ((cycle - 1.06).min(3.75 - cycle) / 0.28).clamp(0.0, 1.0);
            pose.typing = open * open * (3.0 - 2.0 * open);
            pose.pulse = 0.5 + 0.5 * phase(0.36).cos();
            let beat = phase(0.86);
            pose.stride = beat.sin() * (1.0 - pose.typing) + phase(0.36).sin() * pose.typing;
            pose.lift = (0.42 - 0.24 * pose.typing) * pose.stride.powi(2);
            pose.squash = 0.036 * (2.0 * beat).cos();
            pose.gaze = 0.42 * (phase(4.3).sin() * 2.5).tanh();
        }
        Gesto::Pula => {
            let t = time as f32;
            let arc = |start: f32, duration: f32| {
                let u = ((t - start) / duration).clamp(0.0, 1.0);
                4.0 * u * (1.0 - u)
            };
            let jump = arc(0.30, 0.54);
            let rebound = arc(0.96, 0.28);
            pose.lift = 2.45 * jump + 0.54 * rebound;
            pose.squash = 0.13 * arc(0.12, 0.18) - 0.05 * jump
                + 0.105 * arc(0.84, 0.12) + 0.026 * arc(1.24, 0.14);
            pose.wave = (jump * 1.6).min(1.0) + 0.4 * rebound;
            pose.pulse = jump;
            pose.blink = (PI * arc(0.82, 0.16) * 0.5).sin();
        }
        Gesto::Espia => pose.gaze = 0.78 * (phase(4.8).sin() * 2.0).tanh(),
    }
    pose
}

struct AgentSprite<'a> {
    dc: &'a ID2D1DeviceContext,
    brush: &'a ID2D1SolidColorBrush,
    cx: f32,
    top: f32,
    x_unit: f32,
    y_unit: f32,
}

impl AgentSprite<'_> {
    unsafe fn block(&self, x: f32, y: f32, w: f32, h: f32, rgb: u32) {
        let left = self.cx + x * self.x_unit;
        let top = self.top + y * self.y_unit;
        self.brush.SetColor(&agent_color(rgb, 1.0));
        self.dc.FillRectangle(&rf(left, top, left + w * self.x_unit, top + h * self.y_unit), self.brush);
    }

    unsafe fn crab(&self, pose: &AgentPose) {
        let b = |x, y, w, h, color| self.block(x, y, w, h, color);
        for (x, side) in [(-5.0, 1.0), (-3.0, -1.0), (2.0, 1.0), (4.0, -1.0)] {
            let step = (side * pose.stride).max(0.0);
            b(x + 0.38 * step, 7.0, 1.0, 3.0 - step - pose.wave, 0xe39072);
        }
        for (x, side) in [(-8.0, -1.0), (5.5, 1.0)] {
            let y = 4.0 + 0.75 * side * pose.stride - 2.65 * pose.wave;
            b(x, y, 2.5, 2.0, 0xd96d4e);
            b(x, y, 2.5, 1.6, 0xed906a);
        }
        b(-6.0, 0.0, 12.0, 8.0, 0xd67a60);
        b(-6.0, 0.0, 11.6, 7.35, 0xe58c70);
        b(-6.0, 0.0, 12.0, 0.58, 0xf5a788);
        b(-6.0, 0.5, 0.48, 6.0, 0xf5966d);
        for x in [-3.5, 3.5] {
            let h = 1.68 - pose.blink * 1.03;
            let w = 1.2 + pose.blink * 1.05;
            b(x + pose.gaze - w * 0.5, 3.1 - h * 0.5, w, h, 0x21161b);
        }
        if pose.typing > 0.0 {
            let height = 5.6 * pose.typing;
            let y = 10.0 - height;
            b(-5.0, y, 10.0, height, 0x526881);
            b(-4.7, y, 9.4, height * 0.84, 0x839ab4);
            b(-5.5, 10.0 - pose.typing, 11.0, pose.typing, 0xb1c4d6);
            let light = 1.0 + 0.52 * pose.pulse;
            b(-light * 0.5, y + 0.31 * height, light, light * pose.typing, 0x87e4ff);
        }
    }

    unsafe fn cloud(&self, pose: &AgentPose) {
        let b = |x, y, w, h, color| self.block(x, y, w, h, color);
        b(-3.5, 7.0, 2.0, 2.4 + 0.35 * pose.stride - 0.52 * pose.wave, 0xe3eaff);
        b(1.75, 7.0, 2.0, 2.0 - 0.35 * pose.stride - 0.52 * pose.wave, 0xd8e4fb);
        b(-5.5, 2.1, 11.0, 6.3, 0xbbcef0);
        b(-6.5, 3.1, 13.0, 4.35, 0xddeaff);
        b(-5.5, 2.1, 11.0, 5.65, 0xf5f8ff);
        b(-6.5, 3.1, 12.6, 3.75, 0xf5f8ff);
        b(-4.5, 1.1, 7.8, 5.3, 0xffffff);
        b(-3.5, 0.1, 5.25, 4.0, 0xffffff);
        b(-5.5, 2.1, 6.5, 4.5, 0xffffff);
        b(2.6, 1.8, 1.95, 1.8, 0xf5f8ff);
        let x = -3.6 + pose.gaze;
        let span = 1.22 * (1.0 - pose.blink);
        for (dx, dy) in [(0.0, -span), (1.28, 0.0), (0.0, span)] {
            b(x + dx, 4.02 + dy, 1.28, 1.22, 0x101725);
        }
        b(x + 3.65, 5.24, 3.3, 1.22, 0x101725);
        b(x + 3.65, 5.24, 3.3 * pose.pulse, 1.22, 0x295baa);
    }
}

unsafe fn agente_mascote(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, codex: bool, cx: f32, base: f32, p: f32, g: Gesto, t: Option<f64>, fase: f64) {
    let seconds = t.map(|ms| ms * 0.001 + fase);
    let pose = agent_pose(codex, g, seconds);
    let y_unit = p * (1.0 - pose.squash);
    let top = base - 10.0 * y_unit - pose.lift * p;
    let sprite = AgentSprite { dc, brush: br, cx, top, x_unit: p * (1.0 + 0.55 * pose.squash), y_unit };
    if codex {
        sprite.cloud(&pose);
    } else {
        sprite.crab(&pose);
    }
    if g == Gesto::Espia {
        let y = top - p * (1.0 + pose.gaze * 0.55);
        text(dc, br, "?", &fonts().small, rf(cx + 7.0 * p, y - 4.0, cx + 12.0 * p, y + 7.0), agente_cor(codex));
    }
    if g == Gesto::Trabalha && p >= 1.5 {
        for i in 0..3 {
            let phase = seconds.map_or(0.0, |s| (s / 1.2 - i as f64 * 0.17).rem_euclid(1.0) as f32);
            let wave = (std::f32::consts::TAU * phase).sin().max(0.0).powi(2);
            let x = cx + (i as f32 - 1.0) * p * 2.5;
            let y = base - p * (12.1 + wave * 1.45);
            let radius = p * (0.57 + 0.16 * wave);
            br.SetColor(&agent_color(if codex { 0x8aceff } else { 0xffac7a }, 0.5 + 0.5 * wave));
            dc.FillRectangle(&rf(x - radius, y - radius, x + radius, y + radius), br);
        }
    }
}

unsafe fn agente_brilho(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, s_: &str, tf: &IDWriteTextFormat, r: RectF, cor: Cor, t: Option<f64>) {
    let Some(t) = t else {
        text(dc, br, s_, tf, r, cor);
        return;
    };
    text(dc, br, s_, tf, r, col(cor.r, cor.g, cor.b, cor.a * 0.80));
    let w = (r.right - r.left).max(1.0);
    let u = ((t / 2650.0) % 1.0) as f32;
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
        return matches!(st.peek.glyph, PEEK_CLAUDE | PEEK_CODEX) && anim::now() - st.mode_at < 1400.0;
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

unsafe fn agente_peek_icone(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, c: Ponto, glyph: u16, elapsed: f64) {
    let codex = glyph == PEEK_CODEX;
    let time = if s().foto.is_some() { claude_tempo() } else if anim::reduce_motion() { None } else { Some(elapsed) };
    let t = time.unwrap_or(2000.0) as f32 * 0.001;
    let accent = if codex { 0x83caff } else { 0xff9b6c };
    let burst = ((t - 0.30) / 0.98).clamp(0.0, 1.0);
    if burst > 0.0 && burst < 1.0 {
        let spread = 1.0 - (1.0 - burst).powi(3);
        br.SetColor(&agent_color(accent, (1.0 - burst).powi(2) * 0.55));
        let radius = 12.0 + 9.0 * spread;
        dc.DrawEllipse(&ell(c, radius, radius), br, 1.1, None);
        for (i, (dx, dy)) in [(-21.0, -6.0), (-15.0, -17.0), (-6.0, -21.0), (5.0, -19.0),
            (16.0, -16.0), (21.0, -5.0), (-19.0, 6.0), (18.0, 4.0)].into_iter().enumerate() {
            let x = c.x + dx * (0.45 + 0.55 * spread);
            let y = c.y + dy * spread + 11.0 * burst * burst;
            let a = (std::f32::consts::PI * burst).sin();
            let size = if i % 3 == 1 { 2.6 } else { 1.45 };
            br.SetColor(&agent_color([accent, 0xffdd80, 0x79f4cf, 0xf4faff][i % 4], a));
            for (w, h) in [(size, 0.62), (0.62, size)] {
                dc.FillRectangle(&rf(x - w * a, y - h * a, x + w * a, y + h * a), br);
            }
        }
    }
    agente_mascote(dc, br, codex, c.x, c.y + 7.5, 1.5, Gesto::Pula, time, 0.0);
    let u = ((t - 0.77) / 0.34).clamp(0.0, 1.0);
    if u > 0.0 {
        let k = 1.0 + 2.7 * (u - 1.0).powi(3) + 1.7 * (u - 1.0).powi(2);
        let center = pt(c.x + 11.0, c.y + 10.5);
        for (r, color) in [(6.5, 0x0b111e), (5.3, 0x65e8af)] {
            br.SetColor(&agent_color(color, 1.0));
            dc.FillEllipse(&ell(center, r * k, r * k), br);
        }
        let point = |x, y| pt(center.x + x * k, center.y + y * k);
        br.SetColor(&agent_color(0x09392e, 1.0));
        let style = redondo();
        dc.DrawLine(point(-2.35, 0.0), point(-0.65, 1.64), br, 1.5 * k, style.as_ref());
        dc.DrawLine(point(-0.65, 1.64), point(2.45, -1.7), br, 1.5 * k, style.as_ref());
    }
}

unsafe fn agentes_fechada(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, wing_l: f32, wing_r: f32, cy: f32, closed_h: f32) {
    let f = fonts();
    let vivas = agentes_vivos();
    let t = claude_tempo();
    let p = (closed_h * 0.064).clamp(1.0, 1.48);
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
        let unit = if v.codex { p * 1.055 } else { p };
        let w = agente_largura(v.codex, unit);
        agente_mascote(dc, br, v.codex, x + w / 2.0, base, unit, Gesto::Trabalha, t, agente_hash(&v.id));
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
        agente_mascote(dc, br, v.codex, row.left + 17.0, row.top + 27.0, p, Gesto::Trabalha, t, agente_hash(&v.id));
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

#[cfg(test)]
mod agent_motion_tests {
    use super::{agent_pose, Gesto};

    #[test]
    fn completion_lands_once_and_stays_inside_the_badge() {
        for codex in [false, true] {
            for frame in 0..=600 {
                let t = frame as f64 / 100.0;
                let pose = agent_pose(codex, Gesto::Pula, Some(t));
                let top = 7.5 - 15.0 * (1.0 - pose.squash) - 1.5 * pose.lift;
                let unit = 1.5 * (1.0 + 0.55 * pose.squash);
                let arm = top + (4.0 - 2.65 * pose.wave) * 1.5 * (1.0 - pose.squash);
                assert!(top.hypot(6.0 * unit) < 16.0);
                assert!(arm.hypot(8.0 * unit) < 16.0);
                if t >= 1.4 {
                    assert_eq!((pose.lift, pose.squash, pose.wave), (0.0, 0.0, 0.0));
                }
            }
            assert!(agent_pose(codex, Gesto::Pula, Some(0.57)).lift > 2.0);
        }
    }

    #[test]
    fn static_frame_keeps_faces_open_and_feet_grounded() {
        for codex in [false, true] {
            for mode in [Gesto::Trabalha, Gesto::Espia, Gesto::Pula] {
                let pose = agent_pose(codex, mode, None);
                assert_eq!((pose.lift, pose.stride, pose.blink, pose.squash), (0.0, 0.0, 0.0, 0.0));
            }
        }
    }
}
