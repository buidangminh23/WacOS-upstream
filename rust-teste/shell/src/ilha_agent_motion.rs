use crate::ilha_claude::{Activity, Viva};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clawd {
    Still,
    Wave,
    Crab,
    Walk,
    Jump,
    Happy,
    Point,
    Dance,
    Peek,
    Laptop,
    Pencil,
    Cloud,
    CloudStill,
    Inspect,
    Race,
    Soccer,
    Basketball,
    Skate,
    Trumpet,
    Sail,
    Voyage,
}

impl Clawd {
    fn clip(self) -> (usize, usize, u32, [u16; 4]) {
        use Clawd::*;
        match self {
            Still => (0, 1, 40, [14, 21, 25, 16]),
            Wave => (1, 17, 1410, [14, 16, 25, 21]),
            Crab => (18, 20, 1660, [14, 20, 25, 17]),
            Walk => (38, 28, 2330, [14, 19, 25, 18]),
            Jump => (66, 21, 1760, [14, 7, 25, 30]),
            Happy => (87, 21, 1760, [14, 7, 25, 30]),
            Point => (108, 43, 3580, [14, 16, 29, 21]),
            Dance => (151, 20, 3330, [14, 20, 25, 17]),
            Peek => (171, 67, 5580, [0, 20, 13, 17]),
            Laptop => (238, 43, 3583, [14, 14, 35, 23]),
            Pencil => (281, 2, 840, [12, 3, 36, 28]),
            Cloud => (283, 62, 5160, [4, 8, 41, 29]),
            CloudStill => (345, 1, 40, [5, 13, 35, 24]),
            Inspect => (346, 113, 9410, [10, 10, 37, 27]),
            Race => (459, 48, 4010, [1, 4, 51, 33]),
            Soccer => (507, 61, 5080, [9, 14, 35, 23]),
            Basketball => (568, 56, 4660, [10, 20, 33, 17]),
            Skate => (624, 74, 6160, [14, 8, 29, 29]),
            Trumpet => (698, 81, 6760, [2, 16, 50, 21]),
            Sail => (779, 11, 1760, [9, 7, 40, 30]),
            Voyage => (790, 68, 5660, [9, 7, 40, 30]),
        }
    }

    fn source(self, ms: u32) -> RectF {
        let (start, count, duration, [left, top, width, height]) = self.clip();
        let t = ms % duration;
        let frame = start
            + if self == Self::Dance {
                [580, 670, 750, 830, 1000, 1170, 1330, 1500, 1670, 1830, 2000, 2080, 2170, 2330, 2500, 2670, 2830, 3000, 3170, 3330]
                    .partition_point(|&end| end <= t)
            } else {
                t as usize * count / duration as usize
            };
        let x = ((frame % 24) * 55) as f32 + left as f32;
        let y = ((frame / 24) * 37) as f32 + top as f32;
        rf(x, y, x + width as f32, y + height as f32)
    }
}

#[derive(Default)]
struct ClawdAtlas {
    key: usize,
    image: Option<ID2D1Bitmap>,
}

impl ClawdAtlas {
    unsafe fn draw(&mut self, rt: &ID2D1RenderTarget, clip: Clawd, ms: u32, center: Ponto, w: f32, h: f32) -> bool {
        let key = ui::chave_alvo(rt);
        if self.key != key {
            self.image = app2d::load_bitmap_bytes(rt, include_bytes!("../../../icones/menubar/clawd-motion.png"));
            self.key = key;
        }
        let Some(bitmap) = self.image.as_ref() else { return false };
        let src = clip.source(ms);
        let (sw, sh) = (src.right - src.left, src.bottom - src.top);
        let k = (w / sw).min(h / sh);
        let dst = around(center.x, center.y, sw * k, sh * k);
        rt.DrawBitmap(bitmap, Some(&dst), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&src));
        true
    }
}

fn activity_label(activity: Activity) -> String {
    use Activity::*;
    tr(match activity {
        Starting => "Iniciando",
        Thinking => "Pensando",
        Reading => "Lendo…",
        Editing => "Editando",
        Running => "Executando comando",
        Asking => "Esperando resposta",
        Approval => "Aguardando aprovação",
        Responding => "Respondendo",
        Working => "Trabalhando",
    })
}

fn activity_priority(v: &Viva) -> (bool, i64) {
    (matches!(v.activity, Activity::Asking | Activity::Approval), v.activity_ms)
}

fn activity_clock(v: &Viva, time: Option<f64>) -> u32 {
    let Some(t) = time else { return 0 };
    if s().foto.is_some() || v.activity_ms == 0 {
        t as u32
    } else {
        claude_agora_ms().saturating_sub(v.activity_ms).max(0) as u32
    }
}

fn activity_clip(activity: Activity, ms: u32) -> Clawd {
    use Activity::*;
    match activity {
        Starting if ms < 1410 => Clawd::Wave,
        Starting => Clawd::Walk,
        Reading => Clawd::Inspect,
        Editing => Clawd::Laptop,
        Running => Clawd::Crab,
        Asking | Approval => Clawd::Point,
        Responding => Clawd::Pencil,
        Thinking if ms % 8000 < 5160 => Clawd::Cloud,
        Thinking => Clawd::CloudStill,
        Working => Clawd::Walk,
    }
}

fn activity_cloud(activity: Activity, ms: u32) -> AgentPose {
    use Activity::*;
    let phase = (ms % 3600) as f32 * std::f32::consts::TAU / 3600.0;
    let beat = phase * 3.0;
    let mut pose = AgentPose { beat, pulse: 0.5 + 0.5 * beat.sin(), lift: 0.37 * (phase * 2.0).sin(), ..Default::default() };
    match activity {
        Starting => {
            pose.smile = 1.0;
            pose.tilt = 12.0 * beat.sin();
            pose.orbit = 1.0;
            pose.angle = phase * 2.0;
        }
        Thinking => pose.thinking = 1.0,
        Reading => {
            pose.scan = 1.0;
            pose.sweep = 0.5 + 0.5 * (phase * 2.0).cos();
        }
        Editing => pose.cue = AgentCue { act: AgentAct::Reading, progress: phase / std::f32::consts::TAU, weight: 1.0 },
        Running => {
            pose.tilt = -9.0;
            pose.gaze = 0.74;
            pose.pulse = 0.5 + 0.5 * (phase * 9.0).sin();
        }
        Asking | Approval => {
            pose.tilt = (beat.cos() * 1.5).tanh() * 13.0;
            pose.gaze = 0.9;
        }
        Responding => {
            pose.gaze = (phase * 5.0).sin();
            pose.orbit = 0.8;
            pose.angle = beat;
        }
        Working => {}
    }
    pose
}

unsafe fn activity_mark(rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, at: Ponto, activity: Activity, ms: u32, unit: f32, codex: bool) {
    use Activity::*;
    let t = (ms % 1200) as f32 * std::f32::consts::TAU / 1200.0;
    let ink = if codex { 0xa4bbff } else { 0xffab86 };
    let color = match activity {
        Asking | Approval => 0xffd66e,
        Running => 0x68ebbd,
        _ => ink,
    };
    let p = |x: f32, y: f32| pt(at.x + unit * x, at.y + unit * y);
    let style = redondo();
    let line = |x, y, xx, yy| rt.DrawLine(p(x, y), p(xx, yy), br, unit * 1.45, style.as_ref());
    br.SetColor(&agent_color(color, 1.0));
    match activity {
        Asking | Approval => {
            let y = -0.66 * t.sin();
            if activity == Asking {
                for (x1, y1, x2, y2) in
                    [(-2., -2., -1., -3.), (-1., -3., 1., -3.), (1., -3., 2., -2.), (2., -2., 2., -1.), (2., -1., 0., 0.5), (0., 0.5, 0., 1.)]
                {
                    line(x1, y + y1, x2, y + y2);
                }
            } else {
                line(0., y - 3., 0., y + 0.9);
            }
            rt.FillEllipse(&ell(p(0., y + 3.25), unit * 0.91, unit * 0.91), br);
        }
        Reading => {
            let x = 0.65 * t.sin();
            rt.DrawEllipse(&ell(p(x - 0.6, -0.6), 2.2 * unit, 2.2 * unit), br, unit * 1.23, None);
            line(x + 1., 1., x + 2.7, 2.7);
        }
        Starting => {
            let d = 2.85 + t.cos() * 0.65;
            line(-d, 0., d, 0.);
            line(0., -d, 0., d);
        }
        Running => {
            let x = 0.68 * t.sin();
            for dx in [-2.6, 0.75] {
                line(x + dx, -2., x + dx + 1.85, 0.);
                line(x + dx, 2., x + dx + 1.85, 0.);
            }
        }
        Editing | Responding => {
            for i in 0..3 {
                let y = (i - 1) as f32 * 2.46;
                let w = if i == 2 { 0.1 + t.sin() } else { 2.35 - i as f32 * 0.9 };
                line(-2.35, y, w, y);
            }
        }
        Thinking | Working => {
            for i in -1..=1 {
                let wave = (t - i as f32 * 1.5).sin().max(0.0);
                rt.FillEllipse(&ell(p(i as f32 * 2.8, 0.5 - 2.0 * wave), unit, unit), br);
            }
        }
    }
}

include!("ilha_suits.rs");
include!("ilha_team.rs");

unsafe fn session_mascot(
    dc: &ID2D1DeviceContext,
    br: &ID2D1SolidColorBrush,
    v: &Viva,
    cx: f32,
    base: f32,
    p: f32,
    time: Option<f64>,
    gesture: Gesto,
) {
    if gesture == Gesto::Trabalha || (matches!(gesture, Gesto::Paired(_)) && pag().suit_choice.is_some()) {
        if let Some((suit, phase)) = session_suit(time, v.activity, pag().suit_choice, v.codex) {
            let unit = if v.codex { 0.74 } else { 0.81 };
            let center = pt(cx, base - (if v.codex { 5.0 } else { 4.14 } + 0.32 * (phase * 2.0).sin()) * p);
            suit_mascot(dc, br, center, p * unit, v.codex, suit, phase, false);
            return;
        }
    }
    if v.activity == Activity::Working && time.is_some() {
        let offset = if gesture == Gesto::Trabalha { agente_hash(&v.id) } else { 0.0 };
        agente_mascote(dc, br, v.codex, cx, base, p, gesture, time, offset);
        return;
    }
    let ms = activity_clock(v, time);
    let center = pt(cx, base - 5.0 * p);
    if v.codex {
        let pose = if time.is_some() { activity_cloud(v.activity, ms) } else { AgentPose::default() };
        codex_cloud(dc, br, pt(cx, center.y - pose.lift * p), 10.75 * p, &pose);
    } else {
        let clip = if time.is_none() { Clawd::Still } else { activity_clip(v.activity, ms) };
        if !s().clawd.draw(dc, clip, ms, center, 16.0 * p, 11.0 * p) {
            agente_mascote(dc, br, false, cx, base, p, gesture, time, 0.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Excursion {
    Swing,
    Lap,
    Zip,
    Bounce,
    Parade(Clawd),
    Hero(usize),
    Team(usize),
}

const SCENE_MS: f64 = 5400.0;
const SUITS_PER_SET: usize = 5;

impl Excursion {
    fn classic(index: usize) -> Self {
        use Excursion::*;
        match index % 16 {
            0 | 6 | 12 => Swing,
            1 | 8 | 14 => Lap,
            2 => Zip,
            3 => Bounce,
            4 => Parade(Clawd::Skate),
            5 => Parade(Clawd::Race),
            7 => Parade(Clawd::Soccer),
            9 => Parade(Clawd::Basketball),
            10 => Parade(Clawd::Sail),
            11 => Parade(Clawd::Trumpet),
            13 => Parade(Clawd::Voyage),
            _ => Parade(Clawd::Peek),
        }
    }

    fn at(slot: usize, choice: Option<usize>) -> Self {
        if let Some(id) = choice {
            return if slot % 2 == 0 { Self::Hero(id) } else { Self::Team(slot / 2 % TEAM_COUNT) };
        }
        let group = slot / (SUITS_PER_SET + 2);
        match slot % (SUITS_PER_SET + 2) {
            1 => Self::Team(group % TEAM_COUNT),
            n if n == SUITS_PER_SET + 1 => Self::classic(group),
            n => Self::Hero((group * SUITS_PER_SET + n.saturating_sub(1)) % HEROES.len()),
        }
    }

    fn costume(index: usize, codex: bool) -> usize {
        (index + usize::from(codex) * (HEROES.len() / 2)) % HEROES.len()
    }
}

#[derive(Default)]
struct ShowClock {
    elapsed: f64,
    last: Option<f64>,
}

impl ShowClock {
    fn advance(&mut self, now: f64) -> f64 {
        if let Some(last) = self.last.replace(now) {
            self.elapsed += (now - last).clamp(0.0, 250.0);
        }
        self.elapsed
    }
}

fn outside_enabled() -> bool {
    let st = s();
    st.shown
        && st.claude_on
        && matches!(st.mode, Mode::Idle | Mode::Claude | Mode::Media | Mode::Timer)
        && !pag().show_paused
        && !crate::leve::economia()
        && !anim::reduce_motion()
        && !crate::leve::tela_apagada()
        && !st.cl.vivas.iter().any(|v| activity_priority(v).0)
}

unsafe fn paint_outside(target: Option<&ID2D1DeviceContext>) {
    let st = s();
    let enabled = if st.foto.is_some() { target.is_some() && shell::setting("agent_outside", "0") == "1" } else { outside_enabled() };
    if !(enabled && !st.running && st.a.x > 0.98 && st.stage.paint(target, st.wnd, shape_rect(), sc())) {
        st.stage.hide();
    }
}

const ARRIVAL_MS: f64 = 2000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CommandEffect {
    Terminal,
    Message,
    Enter,
    Queue,
    Voice,
    Scan,
    Code,
    Plane,
    Stream,
}

impl CommandEffect {
    const ALL: [Self; 9] = [
        Self::Terminal, Self::Message, Self::Enter, Self::Queue, Self::Voice, Self::Scan, Self::Code, Self::Plane, Self::Stream,
    ];

    fn preview() -> Self {
        shell::setting("agent_effect", "").parse::<usize>().ok()
            .and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Self::Terminal)
    }
}

#[derive(Default)]
struct CommandDeck {
    current: Option<CommandEffect>,
    remaining: Vec<CommandEffect>,
}

impl CommandDeck {
    fn advance(&mut self) {
        use std::hash::BuildHasher;
        if self.remaining.is_empty() {
            self.remaining.extend(CommandEffect::ALL);
            let random = std::collections::hash_map::RandomState::new();
            let last = self.remaining.len() - 1;
            for i in (1..=last).rev() {
                let j = random.hash_one(i) as usize % (i + 1);
                self.remaining.swap(i, j);
            }
            if Some(self.remaining[last]) == self.current {
                self.remaining.swap(last, random.hash_one(0usize) as usize % last);
            }
        }
        self.current = self.remaining.pop();
    }
}

#[derive(Default)]
struct CommandArrivals {
    deck: CommandDeck,
    queued: [Option<f64>; 2],
    started: [Option<f64>; 2],
}

impl CommandArrivals {
    fn observe(&mut self, before: [i64; 2], after: [i64; 2], wall_ms: i64, now: f64) {
        for i in 0..2 {
            if after[i] > before[i] && (0..=6000).contains(&(wall_ms - after[i])) {
                self.queued[i] = Some(now);
            }
        }
    }

    fn frame(&mut self, now: f64) -> [Option<f32>; 2] {
        let mut triggered = false;
        let frames = std::array::from_fn(|i| {
            if self.queued[i].take().is_some_and(|at| now - at < 1500.0) {
                self.started[i] = Some(now);
                triggered = true;
            }
            let elapsed = now - self.started[i]?;
            (elapsed < ARRIVAL_MS).then_some(elapsed as f32)
        });
        if triggered {
            self.deck.advance();
        }
        frames
    }
}

#[derive(Clone, Copy)]
struct IntakeMotion {
    open: f32,
    lift: f32,
    pulse: f32,
    depth: f32,
}

impl IntakeMotion {
    fn at(ms: f32) -> Self {
        let open = agent_ease((ms - 65.0) / 295.0) - agent_ease((ms - 1540.0) / 300.0);
        let lift = agent_ease((ms - 965.0) / 380.0);
        let pulse = agent_ease((ms - 1160.0) / 175.0) - agent_ease((ms - 1335.0) / 405.0);
        let depth = open * (29.0 - 18.0 * lift + 2.5 * pulse);
        Self { open, lift, pulse, depth }
    }

    fn content_scale(self, half_width: f32) -> f32 {
        (half_width / 55.0).min(1.0) * self.open * (1.0 - self.lift)
    }
}

struct CommandInk<'a> {
    rt: &'a ID2D1RenderTarget,
    br: &'a ID2D1SolidColorBrush,
    style: Option<ID2D1StrokeStyle>,
    cx: f32,
    h: f32,
    left: bool,
    right: bool,
}

impl CommandInk<'_> {
    fn at(&self, x: f32, y: f32) -> Ponto {
        pt(self.cx + x, self.h + y)
    }

    fn palette(&self, side: f32) -> (u32, u32, u32) {
        match (self.left, self.right) {
            (true, true) if side < 0.0 => (0xff467c, 0xff9354, 0xffecad),
            (true, true) => (0x7946ff, 0x438bff, 0x84faff),
            (true, _) if side < 0.0 => (0xf52f76, 0xff7057, 0xffc7a2),
            (true, _) => (0xff643b, 0xffae45, 0xfff6b6),
            _ if side < 0.0 => (0x7d3fff, 0x9572ff, 0xe9d7ff),
            _ => (0x2856ff, 0x24bbff, 0x9efffa),
        }
    }

    unsafe fn line(&self, a: Ponto, b: Ponto, d: f32, rgb: u32, opacity: f32) {
        if d < 0.01 || opacity <= 0.0 { return; }
        self.br.SetColor(&agent_color(rgb, opacity));
        self.rt.DrawLine(a, b, self.br, d, self.style.as_ref());
    }

    unsafe fn dot(&self, c: Ponto, r: f32, rgb: u32, opacity: f32) {
        if r < 0.01 || opacity <= 0.0 { return; }
        self.br.SetColor(&agent_color(rgb, opacity));
        self.rt.FillEllipse(&ell(c, r, r), self.br);
    }


    unsafe fn glow(&self, c: Ponto, rx: f32, ry: f32, rgb: u32, opacity: f32) {
        if rx < 0.01 || ry < 0.01 || opacity <= 0.0 { return; }
        let stops = [(0.0, 1.0), (0.26, 0.58), (0.58, 0.17), (1.0, 0.0)]
            .map(|(position, k)| D2D1_GRADIENT_STOP { position, color: agent_color(rgb, k * opacity) });
        let Ok(gs) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: c, gradientOriginOffset: pt(0.0, 0.0), radiusX: rx, radiusY: ry };
        if let Ok(brush) = self.rt.CreateRadialGradientBrush(&props, None, &gs) {
            self.rt.FillRectangle(&around(c.x, c.y, 2.0 * rx, 2.0 * ry), &brush);
        }
    }

    unsafe fn panel(&self, c: Ponto, w: f32, h: f32, radius: f32, rgb: u32, alpha: f32) {
        if w <= 0.0 || h <= 0.0 || alpha <= 0.0 { return; }
        let r = radius.min(w * 0.5).min(h * 0.5);
        self.br.SetColor(&agent_color(rgb, alpha));
        self.rt.FillRoundedRectangle(&comum::rr(around(c.x, c.y, w, h), r, r), self.br);
    }

    unsafe fn draw(&self, effect: CommandEffect, ms: f32) {
        let m = IntakeMotion::at(ms);
        if m.open <= 0.0 || self.cx < 12.0 { return; }
        let half = (self.cx - 9.0).min(65.0) * (0.52 + 0.48 * m.open - 0.32 * m.lift);
        self.rt.PushAxisAlignedClip(&rf(0.0, self.h - 2.0, self.cx * 2.0, self.h + 49.0), D2D1_ANTIALIAS_MODE_ALIASED);
        self.edge(half, m);
        let size = m.content_scale(half);
        if size > 0.01 {
            self.prompt(effect, ms, m, size);
        }
        if m.pulse > 0.0 {
            for i in -1..=1 {
                let f = i as f32;
                let wave = ((ms - 1260.0) * 0.018 - f * 1.4).sin();
                let pos = self.at(f * half.min(7.5), m.depth * 0.4 - wave * 1.25);
                self.dot(pos, 1.8 + 0.36 * wave, if i == 0 { 0xffffff } else { self.palette(f).2 }, m.pulse);
            }
        }
        self.rt.PopAxisAlignedClip();
    }

    unsafe fn edge(&self, half: f32, m: IntakeMotion) {
        let Ok(path) = ui::d2d().CreatePathGeometry() else { return };
        let Ok(sink) = path.Open() else { return };
        let p = |x: f32, y: f32| self.at(x * half, -2.0 + y * (m.depth + 2.0));
        let curve = |x1, y1, x2, y2, x3, y3| D2D1_BEZIER_SEGMENT {
            point1: p(x1, y1), point2: p(x2, y2), point3: p(x3, y3),
        };
        sink.BeginFigure(p(-1.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&curve(-0.64, 0.0, -0.87, 1.0, -0.48, 1.0));
        sink.AddLine(p(0.48, 1.0));
        sink.AddBezier(&curve(0.87, 1.0, 0.64, 0.0, 1.0, 0.0));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if sink.Close().is_err() { return; }

        let (left, a, _) = self.palette(-1.0);
        let (right, b, _) = self.palette(1.0);
        let k = m.open;
        for (side, color) in [(-1.0, left), (1.0, right)] {
            self.glow(p(side * 0.36, 0.95), half * 0.85, 14.0, color, k * (0.44 + 0.4 * m.pulse));
        }
        self.br.SetColor(&agent_color(0x020307, k));
        self.rt.FillGeometry(&path, self.br, None);
        if let Some(tint) = degrade(self.rt, p(0.0, 0.05), p(0.0, 1.0), &[
            (0.0, agent_color(0x000000, k)), (0.55, agent_color(left, 0.10 * k)),
            (1.0, agent_color(right, (0.48 + 0.28 * m.pulse) * k)),
        ]) {
            self.rt.FillGeometry(&path, &tint, None);
        }
        let sweep = 0.17 + 0.66 * agent_ease((m.lift + m.pulse * 0.3).min(1.0));
        if let Some(edge) = degrade(self.rt, p(-1.0, 0.0), p(1.0, 0.0), &[
            (0.0, agent_color(a, 0.0)), (sweep - 0.15, agent_color(a, k)),
            (sweep, agent_color(0xffffff, k)), (sweep + 0.15, agent_color(b, k)), (1.0, agent_color(b, 0.0)),
        ]) {
            self.rt.DrawGeometry(&path, &edge, 1.4 + 0.6 * m.pulse, None);
        }
    }

    unsafe fn prompt(&self, effect: CommandEffect, ms: f32, m: IntakeMotion, size: f32) {
        use CommandEffect::*;
        let c = self.at(0.0, 0.46 * m.depth - 7.0 * m.lift);
        let p = |x: f32, y: f32| pt(c.x + size * x, c.y + size * y);
        let (deep, primary, ink) = self.palette(-1.0);
        let (_, accent, pale) = self.palette(1.0);
        let alpha = m.open * (1.0 - m.lift.powi(3));
        let t = ((ms - 275.0) / 690.0).clamp(0.0, 1.0);
        let line = |x, y, xx, yy, d, rgb| self.line(p(x, y), p(xx, yy), d * size, rgb, alpha);
        let dot = |x, y, r, rgb| self.dot(p(x, y), r * size, rgb, alpha);
        let rect = |x, y, w, h, r, rgb| self.panel(p(x, y), w * size, h * size, r * size, rgb, alpha);
        let arrow = |x: f32, y: f32, d: f32, color| {
            for side in [-1.0, 1.0] {
                line(x, y + side * 3.8, x + d * 4.0, y, 2.0, color);
            }
        };
        let polygon = |points: &[Ponto], color| {
            self.br.SetColor(&agent_color(color, alpha));
            poligono(self.rt, self.br, points);
        };
        match effect {
            Terminal => {
                arrow(-27.0, 0.0, 1.0, ink);
                let mut x = -17.0;
                for (i, (w, color)) in [(13.0, primary), (7.0, 0xffffff), (10.0, pale)].into_iter().enumerate() {
                    let amount = agent_ease(t * 3.6 - i as f32);
                    if amount > 0.0 {
                        rect(x + w * amount * 0.5, 0.0, w * amount, 3.7, 1.85, color);
                        x += (w + 4.0) * amount;
                    }
                }
                rect(x, 0.0, 2.2, 11.0, 1.0, 0xffffff);
            }
            Message => {
                for i in 0..2 {
                    let front = i == 1;
                    let slide = agent_ease(t * 2.2 - i as f32 * 0.7);
                    let x = if front { 7.0 } else { -9.0 };
                    let y = if front { 2.0 } else { -3.0 };
                    let w = 21.0 * slide;
                    rect(x, y, w, 13.0 * slide, 6.5, if front { pale } else { primary });
                    let dir = if front { 1.0 } else { -1.0 };
                    polygon(&[p(x + 5.0 * dir, y), p(x + 9.0 * dir, y + 8.0 * slide), p(x, y + 5.0 * slide)], if front { pale } else { primary });
                    for j in -1..=1 {
                        dot(x + j as f32 * 4.4 * slide, y, 1.2 * slide, 0x131125);
                    }
                }
            }
            Enter => {
                let press = agent_ease((t - 0.4) * 5.0) - agent_ease((t - 0.68) * 4.0);
                for i in 0..3 {
                    let x = -23.0 + 9.0 * i as f32;
                    let hit = (1.0 - (t * 6.0 - i as f32).abs()).max(0.0);
                    rect(x, hit * 1.8, 7.2, 8.0, 2.2, if hit > 0.35 { 0xffffff } else { primary });
                }
                let y = -1.5 + 2.8 * press;
                rect(14.0, 1.6, 25.0, 14.0, 4.0, accent);
                rect(14.0, y, 25.0, 14.0, 4.0, if press > 0.5 { 0xffffff } else { pale });
                line(20.0, y - 3.0, 20.0, y + 1.0, 1.9, 0x0c152b);
                line(20.0, y + 1.0, 9.0, y + 1.0, 1.9, 0x0c152b);
                arrow(13.0, y + 1.0, -1.0, 0x0c152b);
            }
            Queue => {
                for i in 0..3 {
                    let f = i as f32;
                    let arrive = agent_ease(t * 2.4 - f * 0.65);
                    let x = (f - 1.0) * 20.0 * (1.0 - m.lift);
                    let y = 7.0 * (1.0 - arrive);
                    rect(x, y, 16.0 * arrive, 14.0 * arrive, 3.8, [ink, 0xffffff, pale][i]);
                    if arrive > 0.75 {
                        line(x - 4.0, y - 2.0, x + 4.0, y - 2.0, 1.6, 0x101223);
                        line(x - 4.0, y + 2.0, x + 0.5, y + 2.0, 1.6, 0x101223);
                    }
                }
            }
            Voice => {
                for i in -7..=7 {
                    let f = i as f32;
                    let x = 4.1 * f;
                    let wave = (ms * 0.013 - f * 0.85).sin().abs();
                    let envelope = (1.0 - (f * 0.11).abs()) * (1.0 - m.lift);
                    let h = 2.5 + envelope * (3.0 + wave * 13.0);
                    let color = if f.abs() <= 1.0 { 0xffffff } else if wave > 0.8 { self.palette(f).2 } else { self.palette(f).1 };
                    rect(x, 0.0, 2.6, h, 1.3, color);
                }
            }
            Scan => {
                let x = -24.0 + 48.0 * agent_ease(t);
                for (row, w) in [40.0, 29.0, 36.0].into_iter().enumerate() {
                    let y = row as f32 * 6.0 - 6.0;
                    rect(-20.0 + w * 0.5, y, w, 2.6, 1.3, 0x444462);
                    let fill = (x + 20.0).clamp(0.0, w);
                    rect(-20.0 + fill * 0.5, y, fill, 2.6, 1.3, if row == 1 { ink } else { pale });
                }
                self.glow(p(x, 0.0), 10.0 * size, 15.0 * size, accent, alpha);
                line(x, -8.0, x, 8.0, 2.2, 0xffffff);
            }
            Code => {
                for side in [-1.0, 1.0] {
                    let gap = 9.0 + 14.0 * (1.0 - agent_ease(t * 1.4));
                    for dy in [-1.0, 1.0] {
                        line(side * gap, dy * 5.7, side * (gap + 6.2), 0.0, 2.7, self.palette(side).2);
                    }
                }
                let stroke = agent_ease(t * 2.0 - 0.65);
                line(2.7, -7.0, 2.7 - 5.4 * stroke, -7.0 + 14.0 * stroke, 2.5 * stroke, 0xffffff);
            }
            Plane => {
                let x = -17.0 + 32.0 * agent_ease(t) - 12.0 * m.lift;
                let y = 1.5 - 2.4 * t;
                for i in 0..7 {
                    let f = i as f32;
                    let tx = x - 13.0 - 4.7 * f;
                    if tx > -35.0 {
                        dot(tx, y + 2.5 * (f * 0.82 + t * 5.0).sin(), 1.5 - 0.14 * f, if i < 3 { ink } else { primary });
                    }
                }
                polygon(&[p(x - 10.0, y - 1.0), p(x + 10.0, y - 8.0), p(x - 3.0, y + 3.0)], 0xffffff);
                polygon(&[p(x - 3.0, y + 3.0), p(x + 10.0, y - 8.0), p(x - 2.0, y + 9.0)], primary);
                polygon(&[p(x + 10.0, y - 8.0), p(x + 5.5, y + 8.0), p(x - 1.0, y + 4.0)], pale);
            }
            Stream => {
                for side in [-1.0, 1.0] {
                    let (_, color, tip) = self.palette(side);
                    for i in 0..3 {
                        let u = (t * 1.3 + i as f32 / 3.0).fract();
                        let x = side * (34.0 - 22.0 * u);
                        let opacity = alpha * (std::f32::consts::PI * u).sin();
                        for dy in [-1.0, 1.0] {
                            self.line(p(x, dy * 3.4), p(x - side * 3.6, 0.0), 2.0 * size, if u > 0.45 { tip } else { color }, opacity);
                        }
                    }
                }
                let beat = (t * std::f32::consts::PI * 4.0).sin();
                self.glow(c, size * 14.0, size * 11.0, deep, alpha);
                rect(0.0, 0.0, 10.0 + beat, 12.0 + beat, 3.0, 0xffffff);
                rect(0.0, 0.0, 5.0, 6.0, 1.6, deep);
            }
        }
    }
}

#[derive(Default)]
struct AgentStage {
    arrivals: CommandArrivals,
    surface: ui::Surface,
    atlas: ClawdAtlas,
    visible: bool,
    travel: f32,
    clock: ShowClock,
}

impl AgentStage {
    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.surface.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
        self.travel = 0.0;
        self.clock.last = None;
    }

    unsafe fn paint(&mut self, target: Option<&ID2D1DeviceContext>, owner: HWND, bounds: RectF, scale: f32) -> bool {
        let photo = target.is_some();
        let choice = pag().suit_choice;
        let now = if photo { claude_tempo().unwrap_or_default() } else { anim::now() };
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        let margin = 40.0;
        let origin = pt(bounds.left - margin, bounds.top);
        let mut pos = POINT::default();
        let rt: ID2D1RenderTarget = if let Some(dc) = target {
            dc.clone().into()
        } else {
            if self.surface.hwnd.0.is_null() {
                return false;
            }
            let mut rect = RECT::default();
            if GetWindowRect(owner, &mut rect).is_err() || !IsWindowVisible(owner).as_bool() {
                return false;
            }
            pos.x = rect.left + (origin.x * scale).round() as i32;
            pos.y = rect.top + (origin.y * scale).round() as i32;
            let Some(rt) =
                ui::begin(&mut self.surface, ((width + 2.0 * margin) * scale).ceil() as i32, ((height + 56.0) * scale).ceil() as i32, scale)
            else {
                return false;
            };
            rt
        };
        let mut base = mat::ident();
        rt.GetTransform(&mut base);
        let local = if photo { mat::trans(bounds.left, bounds.top) } else { mat::trans(margin, 0.0) };
        rt.SetTransform(&mat::mul(&local, &base));
        let ok = if let Ok(br) = rt.CreateSolidColorBrush(&WHITE, None) {
            let frames = if photo {
                match shell::setting("agent_command", "").as_str() {
                    "claude" => [Some(now as f32), None],
                    "codex" => [None, Some(now as f32)],
                    "both" => [Some(now as f32); 2],
                    _ => [None; 2],
                }
            } else {
                self.arrivals.frame(now)
            };
            let show = frames.iter().flatten().fold(1.0f32, |k, &ms| {
                k.min(1.0 - agent_ease(ms / 150.0) + agent_ease((ms - (ARRIVAL_MS as f32 - 160.0)) / 160.0))
            });
            let elapsed = if photo { now } else if show < 1.0 {
                self.clock.last = Some(now);
                self.clock.elapsed
            } else { self.clock.advance(now) };
            let mut scene = Excursion::at((elapsed / SCENE_MS) as usize, choice);
            if photo {
                if let Ok(i) = shell::setting("agent_duel", "").parse::<usize>() {
                    scene = Excursion::Team(i % TEAM_COUNT);
                } else if let Some(id) = choice {
                    scene = Excursion::Hero(id);
                }
            }
            let u = (elapsed.rem_euclid(SCENE_MS) / SCENE_MS) as f32;
            let ms = match scene {
                Excursion::Parade(clip) => (u * (clip.clip().2.max(3520) + 600) as f32) as u32,
                _ => (u * SCENE_MS as f32) as u32,
            };
            self.travel = show * agent_ease(u.min(1.0 - u) / 0.045);
            if let Excursion::Team(index) = scene {
                hero_team(&rt, &br, width, height, index, u, self.travel, choice.and_then(|i| HEROES.get(i).copied()));
            } else {
                for (codex, side) in [(false, -1.0), (true, 1.0)] {
                    self.actor(&rt, &br, width, height, scene, u, ms, side, codex, show);
                }
            }
            if let Some(ms) = frames.into_iter().flatten().reduce(f32::min) {
                let [left, right] = frames.map(|frame| frame == Some(ms));
                let effect = if photo { CommandEffect::preview() } else { self.arrivals.deck.current.unwrap_or(CommandEffect::Terminal) };
                let ink = CommandInk { rt: &rt, br: &br, style: redondo(), cx: width * 0.5, h: height, left, right };
                ink.draw(effect, ms);
            }
            true
        } else {
            false
        };
        rt.SetTransform(&base);
        if !photo {
            ui::end(&mut self.surface, true, pos);
            if ok && !self.visible {
                let _ = ShowWindow(self.surface.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
        }
        ok
    }

    unsafe fn actor(
        &mut self,
        rt: &ID2D1RenderTarget,
        br: &ID2D1SolidColorBrush,
        w: f32,
        h: f32,
        scene: Excursion,
        u: f32,
        ms: u32,
        side: f32,
        codex: bool,
        show: f32,
    ) {
        use std::f32::consts::{PI, TAU};
        use Excursion::*;
        let k = if scene == Lap {
            let local = u - side * 0.058;
            show * agent_ease((local.min(1.0 - local) - 0.06) / 0.07)
        } else {
            self.travel
        };
        if k < 0.01 {
            return;
        }
        let rgb = if codex { 0x91b1ff } else { 0xffaa77 };
        let phase = TAU * u;
        let style = redondo();
        let stroke = |p, q, width, color, opacity| {
            br.SetColor(&agent_color(color, opacity));
            rt.DrawLine(p, q, br, width, style.as_ref());
        };
        let spot = |p, r, color, opacity| {
            br.SetColor(&agent_color(color, opacity));
            rt.FillEllipse(&ell(p, r, r), br);
        };
        let mut clip = Clawd::Walk;
        let mut angle = 0.0;
        let mut size = 22.0;
        let center = match scene {
            Team(_) => return,
            Hero(index) => {
                let hero = pag().suit_choice.unwrap_or_else(|| Excursion::costume(index, codex));
                return hero_scene(rt, br, w, h, side, HEROES[hero], codex, u, k);
            }
            Swing => {
                let anchor = pt(w * (0.5 + 0.19 * side), h - 0.7);
                let theta = 0.92 * (phase * 2.0 + side * 0.21).sin();
                let length = k * 31.0;
                let pos = pt(anchor.x + length * theta.sin(), anchor.y + length * theta.cos());
                let grip = pt(pos.x - k * 6.5 * (theta * 0.62).sin(), pos.y - k * 6.5 * (theta * 0.62).cos());
                stroke(anchor, grip, 2.3 * k, 0x0f1425, 0.75);
                stroke(anchor, grip, 1.05 * k, 0xffdfaf, 1.0);
                spot(anchor, 2.4 * k, 0x151522, 1.0);
                spot(anchor, 1.38 * k, rgb, 1.0);
                angle = -theta.to_degrees() * 0.62;
                pos
            }
            Lap => {
                let t = ((u - 0.06 - side * 0.058) / 0.88).clamp(0.0, 1.0);
                let distance = (w - 2.0 + 30.0 * PI) * t;
                let radius = 15.0;
                let (x, y, dir) = if distance < radius * PI {
                    let a = distance / radius;
                    (1.0 - radius * a.sin(), h - 2.0 - radius * a.cos(), -a.cos())
                } else if distance < radius * PI + w - 2.0 {
                    (1.0 + distance - radius * PI, h + 13.0, 1.0)
                } else {
                    let a = ((distance - radius * PI - w + 2.0) / radius).min(PI);
                    (w - 1.0 + radius * a.sin(), h - 2.0 + radius * a.cos(), a.cos())
                };
                let y = y + (phase * 11.0).sin().abs() * 2.5;
                for i in 0..3 {
                    let dx = dir * (10.0 + 2.1 * i as f32);
                    let dy = i as f32 * 2.7 - 2.7;
                    stroke(pt(x - dx, y + dy), pt(x - dx - dir * 4.0 * k, y + dy), 1.15 * k, rgb, k * 0.76);
                }
                angle = 10.0 * dir;
                clip = Clawd::Crab;
                pt(x, y)
            }
            Zip => {
                let left = pt(10.0, h - 0.6);
                let right = pt(w - 10.0, h - 0.6);
                let track = |f: f32| pt(left.x + (w - 20.0) * f, h - 0.6 + 62.0 * f * (1.0 - f) * k);
                if side <= 0.0 {
                    for i in 0..22 {
                        stroke(track(i as f32 / 22.0), track((i + 1) as f32 / 22.0), 1.18, 0xffcf86, k);
                    }
                    for p in [left, right] {
                        spot(p, 1.9 * k, 0xffdb91, 1.0);
                    }
                }
                let f = 0.5 + side * 0.15 - (if side == 0.0 { 0.46 } else { 0.31 }) * phase.cos();
                let hook = track(f);
                spot(hook, 2.8 * k, 0x192435, 1.0);
                spot(hook, 1.5 * k, rgb, 1.0);
                stroke(hook, pt(hook.x, hook.y + 10.0 * k), 1.24 * k, rgb, 1.0);
                angle = phase.sin() * 14.0;
                pt(hook.x, hook.y + 14.0 * k)
            }
            Bounce => {
                let q = (u * 4.0 + 0.2 * side).rem_euclid(1.0);
                let arc = 4.0 * q * (1.0 - q);
                let x = w * (0.5 + side * 0.19) - 19.0 * (phase * 2.0).cos();
                let y = h + 31.0 - 19.0 * arc;
                for i in [-1.0, 1.0] {
                    spot(pt(x + i * (7.0 + arc * 5.0), h + 35.0), 1.65 * k, rgb, (1.0 - arc) * k);
                }
                angle = 360.0 * agent_ease((q - 0.12) / 0.76);
                pt(x, y)
            }
            Parade(action) => {
                clip = action;
                size = 32.0;
                let drift = match action {
                    Clawd::Race | Clawd::Skate | Clawd::Voyage | Clawd::Sail => -0.23 * w * phase.cos(),
                    _ => 4.0 * phase.sin(),
                };
                pt(w * (0.5 + side * 0.18) + drift, h + 20.0 + 1.6 * (phase * 3.0).sin())
            }
        };
        let mut base = mat::ident();
        rt.GetTransform(&mut base);
        rt.SetTransform(&mat::mul(&mat::rot(angle, center.x, center.y), &base));
        let pose = AgentPose {
            gaze: 0.54 * phase.sin(),
            stride: (phase * 12.0).sin(),
            wave: 0.9,
            shades: if scene == Swing { 1.0 } else { 0.0 },
            sweep: (u * 3.0).fract(),
            smile: if matches!(scene, Swing | Bounce) { 1.0 } else { 0.0 },
            ..Default::default()
        };
        if codex {
            codex_cloud(rt, br, center, 16.5 * k, &pose);
        } else if scene == Swing || !self.atlas.draw(rt, clip, ms.saturating_sub(250), center, size * k, (size * 0.74) * k) {
            let sprite = AgentSprite { dc: rt, brush: br, cx: center.x, top: center.y - 6.65 * k, x_unit: 1.35 * k, y_unit: 1.35 * k };
            sprite.crab(&pose);
            for sign in [-1.0, 1.0] {
                for (x, y, color) in
                    [(6.0, 1.0, 0xd87656), (5.0, 0.0, 0xd87656), (4.0, -1.0, 0xf08f6c), (2.0, -1.8, 0xf08f6c), (0.0, -2.0, 0xffaf83)]
                {
                    sprite.block(if sign < 0.0 { -x - 2.0 } else { x }, y, 2.0, 1.85, color);
                }
            }
        }
        rt.SetTransform(&base);
    }
}

#[cfg(test)]
mod agent_stage_tests {
    use super::*;

    #[test]
    fn command_deck_plays_every_effect_once_and_never_repeats_across_refills() {
        let mut deck = CommandDeck::default();
        for _ in 0..128 {
            let mut seen = Vec::new();
            for _ in CommandEffect::ALL {
                let previous = deck.current;
                deck.advance();
                assert_ne!(previous, deck.current);
                let effect = deck.current.unwrap();
                assert!(!seen.contains(&effect));
                seen.push(effect);
            }
            assert!(CommandEffect::ALL.iter().all(|effect| seen.contains(effect)));
            assert!(deck.remaining.is_empty());
        }
    }

    #[test]
    fn command_deck_advances_once_on_visibility_and_not_on_repaints() {
        let mut arrivals = CommandArrivals::default();
        arrivals.observe([0; 2], [9990, 9991], 10000, 50.0);
        assert_eq!(arrivals.deck.current, None);
        assert_eq!(arrivals.frame(100.0), [Some(0.0); 2]);
        let first = arrivals.deck.current.unwrap();
        for time in [100.0, 130.0, 450.0, 710.0] {
            arrivals.frame(time);
            assert_eq!(arrivals.deck.current, Some(first));
            assert_eq!(arrivals.deck.remaining.len(), CommandEffect::ALL.len() - 1);
        }
        arrivals.observe([9990, 9991], [10690, 9991], 10700, 750.0);
        arrivals.frame(780.0);
        assert_ne!(arrivals.deck.current, Some(first));
        assert_eq!(arrivals.deck.remaining.len(), CommandEffect::ALL.len() - 2);
    }

    #[test]
    fn new_commands_start_on_first_visible_frame_and_expire_independently() {
        let mut arrivals = CommandArrivals::default();
        arrivals.observe([0, 0], [9000, 9500], 10000, 50.0);
        assert_eq!(arrivals.frame(400.0), [Some(0.0); 2]);
        arrivals.observe([9000, 9500], [9000, 9500], 10500, 550.0);
        assert_eq!(arrivals.frame(550.0), [Some(150.0); 2]);
        arrivals.observe([9000, 9500], [9000, 11000], 11010, 1010.0);
        assert_eq!(arrivals.frame(1010.0), [Some(610.0), Some(0.0)]);
        assert_eq!(arrivals.frame(400.0 + ARRIVAL_MS), [None, Some(ARRIVAL_MS as f32 - 610.0)]);
        assert_eq!(arrivals.frame(1010.0 + ARRIVAL_MS), [None; 2]);
    }

    #[test]
    fn stale_commands_are_not_replayed_after_a_pause() {
        let mut arrivals = CommandArrivals::default();
        arrivals.observe([0; 2], [100, 20000], 10000, 10.0);
        assert_eq!(arrivals.frame(20.0), [None; 2]);
        arrivals.observe([100, 0], [9500, 9200], 10000, 40.0);
        assert_eq!(arrivals.frame(3000.0), [None; 2]);
        assert!(arrivals.deck.current.is_none());
    }

    #[test]
    fn command_intake_collapses_into_the_notch_and_releases_the_stage() {
        let ready = IntakeMotion::at(800.0);
        assert_eq!(ready.depth, 29.0);
        assert_eq!(ready.content_scale(60.0), 1.0);
        assert_eq!(ready.pulse, 0.0);
        let mut last = 1.0;
        for ms in (0..=ARRIVAL_MS as u32).step_by(5) {
            let m = IntakeMotion::at(ms as f32);
            assert!((0.0..=29.0).contains(&m.depth));
            for half in [12.0, 35.0, 65.0] {
                assert!(m.content_scale(half) * 35.0 <= half * 0.65);
            }
            if ms >= 965 {
                let size = m.content_scale(65.0);
                assert!(size <= last);
                last = size;
            }
        }
        let received = IntakeMotion::at(1350.0);
        assert_eq!(received.lift, 1.0);
        assert!(received.pulse > 0.99);
        assert_eq!(received.content_scale(65.0), 0.0);
        assert_eq!(IntakeMotion::at(1840.0).depth, 0.0);
    }

    #[test]
    fn every_clawd_frame_stays_in_the_atlas_and_loops() {
        use Clawd::*;
        let mut total = 0;
        for clip in [
            Still, Wave, Crab, Walk, Jump, Happy, Point, Dance, Peek, Laptop, Pencil, Cloud, CloudStill, Inspect, Race, Soccer, Basketball,
            Skate, Trumpet, Sail, Voyage,
        ] {
            let (start, count, duration, _) = clip.clip();
            assert_eq!(start, total);
            let mut seen = std::collections::HashSet::new();
            for ms in 0..duration {
                let src = clip.source(ms);
                assert!(src.left >= 0.0 && src.right <= 1320.0 && src.top >= 0.0 && src.bottom <= 1332.0);
                seen.insert((src.left as u32, src.top as u32));
            }
            assert_eq!(seen.len(), count);
            assert_eq!(clip.source(0).left, clip.source(duration).left);
            total += count;
        }
        assert_eq!(total, 858);
    }

    #[test]
    fn continuous_rotation_covers_each_suit_and_duel_before_repeating() {
        let slots = (SUITS_PER_SET + 2) * TEAM_COUNT;
        for codex in [false, true] {
            let mut suits = vec![0; HEROES.len()];
            let mut teams = [0; TEAM_COUNT];
            let mut classics = 0;
            for slot in 0..slots {
                match Excursion::at(slot, None) {
                    Excursion::Hero(i) => suits[Excursion::costume(i, codex)] += 1,
                    Excursion::Team(i) => teams[i] += 1,
                    _ => classics += 1,
                }
            }
            assert!(suits.iter().all(|&n| n == 1));
            assert_eq!(teams, [1; TEAM_COUNT]);
            assert_eq!(classics, TEAM_COUNT);
        }
        assert_eq!(Excursion::at(slots, None), Excursion::Hero(0));
        for i in 0..16 {
            assert_eq!(Excursion::at((i + 1) * (SUITS_PER_SET + 2) - 1, None), Excursion::classic(i));
        }
    }

    #[test]
    fn show_clock_resumes_without_skipping_scenes() {
        let mut clock = ShowClock::default();
        assert_eq!(clock.advance(1000.0), 0.0);
        assert_eq!(clock.advance(1033.0), 33.0);
        clock.last = None;
        assert_eq!(clock.advance(91000.0), 33.0);
        assert_eq!(clock.advance(91033.0), 66.0);
        assert_eq!(clock.advance(100000.0), 316.0);
    }

    #[test]
    fn selected_costumes_stay_selected_between_duels() {
        for hero in 0..HEROES.len() {
            for i in 0..TEAM_COUNT {
                assert_eq!(Excursion::at(i * 2, Some(hero)), Excursion::Hero(hero));
                assert_eq!(Excursion::at(i * 2 + 1, Some(hero)), Excursion::Team(i));
            }
        }
    }

    #[test]
    fn hero_motion_fits_the_stage_and_keeps_both_faces_apart() {
        for suit in HEROES.map(|hero| hero.style().1) {
            for w in [84.0, 127.0, 196.0] {
                for i in 0..=540 {
                    let u = i as f32 / 540.0;
                    let (x, _, _) = suit.motion(w, -1.0, u);
                    let (xx, _, _) = suit.motion(w, 1.0, u);
                    assert!(xx - x >= 40.0);
                    assert!(x <= w * 0.5 - 20.0 && xx >= w * 0.5 + 20.0);
                    for side in [-1.0, 0.0, 1.0] {
                        let (x, y, angle) = suit.motion(w, side, u);
                        assert!(x >= -18.0 && x <= w + 18.0);
                        assert!((14.0..=36.0).contains(&y) && angle.is_finite());
                    }
                }
            }
        }
    }

    #[test]
    fn costumes_respect_attention_and_reduced_motion() {
        assert!(session_suit(None, Activity::Thinking, None, false).is_none());
        for activity in [Activity::Asking, Activity::Approval] {
            assert!(session_suit(Some(10100.0), activity, Some(0), true).is_none());
        }
        let mut seen = std::collections::HashSet::new();
        for (i, hero) in HEROES.into_iter().enumerate() {
            assert!(seen.insert(hero.name()));
            for codex in [false, true] {
                assert_eq!(session_suit(Some(11000.0), Activity::Running, Some(i), codex).unwrap().0, hero);
                assert_eq!(session_suit(None, Activity::Reading, Some(i), codex).unwrap().1, 0.0);
            }
        }
    }

    #[test]
    fn waiting_sessions_win_over_later_background_work() {
        let waiting = Viva { activity: Activity::Asking, activity_ms: 200, ..Default::default() };
        let running = Viva { activity: Activity::Running, activity_ms: 500, ..Default::default() };
        assert!(activity_priority(&waiting) > activity_priority(&running));
        assert_eq!(activity_clip(Activity::Asking, 5100), Clawd::Point);
        assert_eq!(activity_clip(Activity::Editing, 350), Clawd::Laptop);
        assert_eq!(activity_clip(Activity::Reading, 350), Clawd::Inspect);
    }
}
