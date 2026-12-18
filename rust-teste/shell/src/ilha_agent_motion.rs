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

const ARRIVAL_MS: f64 = 1650.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CommandEffect {
    Aurora,
    Orbit,
    Butterfly,
    Waveform,
    Constellation,
    Meteors,
    Bloom,
    Fireworks,
    Ripple,
}

impl CommandEffect {
    const ALL: [Self; 9] = [
        Self::Aurora, Self::Orbit, Self::Butterfly, Self::Waveform, Self::Constellation,
        Self::Meteors, Self::Bloom, Self::Fireworks, Self::Ripple,
    ];

    fn preview() -> Self {
        shell::setting("agent_effect", "").parse::<usize>().ok()
            .and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Self::Aurora)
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

fn command_ribbon(w: f32, h: f32, inset: f32, radius: f32, side: f32, t: f32, strand: f32, phase: f32) -> Ponto {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let cx = w * 0.5;
    let edge = cx - inset - radius;
    let r = radius + 1.8;
    let bend = FRAC_PI_2 * r;
    let distance = t * (bend + edge);
    if distance < bend {
        let (sn, cs) = (distance / r).sin_cos();
        return pt(cx + side * (edge + r * cs), h - radius + r * sn);
    }
    let u = ((distance - bend) / edge).clamp(0.0, 1.0);
    let wave = (PI * u).sin().powi(2);
    let twist = (TAU * u - phase + strand * 2.1 + side * 0.48).sin();
    let y = 1.8 + 14.2 * agent_ease(u) + wave * (3.4 + 5.8 * twist);
    pt(cx + side * edge * (1.0 - u), h + y)
}

unsafe fn command_star(rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, center: Ponto, radius: f32, angle: f32, color: Cor) {
    if radius < 0.2 { return; }
    let (sn, cs) = angle.sin_cos();
    let points: [Ponto; 32] = std::array::from_fn(|i| {
        let (y, x) = (std::f32::consts::TAU * i as f32 / 32.0).sin_cos();
        let (x, y) = (x.powi(3) * radius * 0.84, y.powi(3) * radius);
        pt(center.x + x * cs - y * sn, center.y + x * sn + y * cs)
    });
    br.SetColor(&color);
    poligono(rt, br, &points);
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

    unsafe fn star(&self, c: Ponto, r: f32, angle: f32, rgb: u32, opacity: f32) {
        command_star(self.rt, self.br, c, r, angle, agent_color(rgb, opacity));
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

    unsafe fn draw(&self, effect: CommandEffect, ms: f32) {
        use CommandEffect::*;
        let t = ((ms - 75.0) / 1450.0).clamp(0.0, 1.0);
        let k = agent_ease(t / 0.2) * agent_ease((1.0 - t) / 0.22);
        if k <= 0.0 { return; }
        match effect {
            Aurora => self.aurora(ms),
            Orbit => self.orbit(t, k),
            Butterfly => self.butterfly(t, k),
            Waveform => self.waveform(t, k),
            Constellation => self.constellation(t, k),
            Meteors => self.meteors(t),
            Bloom => self.bloom(t, k),
            Fireworks => self.fireworks(t),
            Ripple => self.ripple(t),
        }
    }

    unsafe fn orbit(&self, t: f32, k: f32) {
        use std::f32::consts::{PI, TAU};
        let c = self.at(0.0, 24.0 * k);
        let (dark, mid, pale) = self.palette(-1.0);
        let (_, bright, tip) = self.palette(1.0);
        let point = |a: f32, r: f32| {
            let (sn, cs) = a.sin_cos();
            pt(c.x + 39.0 * r * cs * k, c.y + (8.5 * sn - 9.0 * cs) * r * k)
        };
        let ring = |start: f32| {
            for i in 0..36 {
                let a = start + PI * i as f32 / 36.0;
                let color = self.palette(a.cos()).1;
                for (radius, d, rgb, alpha) in [(1.0, 4.4, color, 0.18), (1.0, 1.35, color, 0.88), (1.15, 0.6, tip, 0.76)] {
                    self.line(point(a, radius), point(a + PI / 36.0, radius), k * d, rgb, alpha * k);
                }
            }
            for i in 0..3 {
                let a = (t * 1.32 + i as f32 / 3.0).fract() * TAU;
                if a < start || a >= start + PI { continue; }
                let p = point(a, 1.0);
                self.glow(p, 7.0, 7.0, tip, k);
                self.dot(p, 1.7 * k, 0xffffff, k);
            }
        };
        self.glow(c, 46.0, 23.0, dark, 0.75 * k);
        ring(PI);
        let r = 13.5 * k;
        self.dot(c, r + 0.65 * k, pale, k);
        if let Some(gradient) = degrade(self.rt, pt(c.x - r * 0.55, c.y - r), pt(c.x + r * 0.35, c.y + r), &[
            (0.0, agent_color(0xffffff, k)), (0.25, agent_color(bright, k)), (0.5, agent_color(mid, k)),
            (0.74, agent_color(dark, k)), (1.0, agent_color(0x140e32, k)),
        ]) {
            self.rt.FillEllipse(&ell(c, r, r), &gradient);
        }
        ring(0.0);
        for (i, (x, y)) in [(-35.0, 11.0), (28.0, 38.0), (54.0, 18.0), (-52.0, 22.0)].into_iter().enumerate() {
            self.star(self.at(x, y), (2.5 + 1.4 * (t * 12.0 + i as f32).cos()) * k, 0.2, tip, k);
        }
    }

    unsafe fn butterfly(&self, t: f32, k: f32) {
        let beat = (t * 23.0).sin();
        let c = self.at(11.0 * (t * std::f32::consts::TAU).sin(), (24.0 - 2.6 * beat) * k);
        for side in [-1.0, 1.0] {
            let (dark, mid, light) = self.palette(side);
            let span = (0.73 + 0.27 * beat) * k;
            let p = |x: f32, y: f32| pt(c.x + side * span * x, c.y + k * (y + x * 0.075 * beat));
            self.glow(p(12.0, 0.0), 28.0, 21.0, dark, 0.48 * k);
            for (wing, dx, dy) in [(0.0, 19.0, 14.0), (1.0, 29.0, -17.0)] {
                let leaf = |f: f32, width: f32| {
                    let a = (std::f32::consts::PI * f).sin().max(0.0).sqrt() * width;
                    p(dx * f + 3.0 * a, dy * f + (8.0 - wing) * a)
                };
                let points: [Ponto; 32] = std::array::from_fn(|i| {
                    if i <= 16 { leaf(i as f32 / 16.0, 1.0) } else { leaf((32 - i) as f32 / 16.0, -1.0) }
                });
                self.br.SetColor(&agent_color(dark, k));
                poligono(self.rt, self.br, &points);
                for i in 0..32 {
                    self.line(points[i], points[(i + 1) % 32], 1.15 * k, light, k);
                }
                for j in [-0.57, 0.0, 0.57] {
                    let spot = leaf(0.73, j);
                    self.line(c, spot, 2.5 * k, mid, k);
                    self.line(c, spot, 0.72 * k, light, k);
                    self.dot(spot, 1.55 * k, light, k);
                }
            }
            self.line(p(0.0, -4.0), p(4.5, -10.0), 0.8 * k, light, k);
            self.dot(p(4.5, -10.0), k, light, k);
            for i in 0..5 {
                let f = (t * 1.35 + i as f32 / 5.0).fract();
                let power = k * (std::f32::consts::PI * f).sin();
                self.star(self.at(side * (28.0 + 28.0 * f), 39.0 - 29.0 * f + 3.0 * (i as f32 * 4.0).sin()), 3.1 * power, f, light, power);
            }
        }
        self.line(pt(c.x, c.y - 5.0 * k), pt(c.x, c.y + 8.0 * k), 2.2 * k, 0xfff6ed, k);
        self.dot(pt(c.x, c.y - 5.0 * k), 1.85 * k, 0xffffff, k);
    }

    unsafe fn waveform(&self, t: f32, k: f32) {
        let w = (self.cx - 8.0).min(77.0);
        for i in -16..=16 {
            let x = i as f32 / 16.0;
            let (dark, mid, light) = self.palette(x);
            let crest = (1.0 - ((x.abs() - 1.16 * t + 0.12) * 3.4).abs()).max(0.0);
            let a = (0.5 + 0.5 * (x * 14.0 - t * 17.0).sin()) * (1.0 - x * x);
            let height = 1.1 + k * (10.0 * a + 7.5 * crest);
            let y = 21.0 + 2.0 * (x * 4.0 + t * 9.0).sin();
            let p = |dy: f32| self.at(w * x, y + dy);
            let opacity = k * agent_ease((t * 6.0 - x.abs()) * 2.0);
            self.line(p(-height), p(height), 8.0, dark, 0.2 * opacity);
            self.line(p(-height), p(height), 2.55, mid, opacity);
            self.line(p(-height), p(0.0), 1.4, light, opacity * (0.44 + 0.56 * crest));
            self.dot(p(-height), 1.22, 0xffffff, opacity * crest);
        }
    }

    unsafe fn constellation(&self, t: f32, k: f32) {
        let points = [(-58.0, 25.0), (-44.0, 11.0), (-24.0, 19.0), (-13.0, 36.0), (0.0, 13.0),
            (15.0, 29.0), (31.0, 11.0), (47.0, 31.0), (58.0, 17.0)];
        let node = |i: usize| {
            let (x, y) = points[i];
            self.at(x, y + 2.8 * (t * 6.0 + i as f32).sin())
        };
        for (i, (a, b)) in [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (2, 4), (3, 5), (5, 7)].into_iter().enumerate() {
            let u = agent_ease((t * 16.0 - i as f32) / 1.6);
            if u <= 0.0 { continue; }
            let p = node(a);
            let q = node(b);
            let end = pt(p.x + (q.x - p.x) * u, p.y + (q.y - p.y) * u);
            let (_, mid, light) = self.palette(p.x - self.cx);
            self.line(p, end, 3.2, mid, k * 0.32);
            self.line(p, end, 0.83, light, k * 0.94);
            self.dot(end, 1.9, 0xffffff, k);
        }
        for (i, &(x, _)) in points.iter().enumerate() {
            let p = node(i);
            let (_, mid, light) = self.palette(x);
            let a = k * agent_ease((t * 16.0 - i as f32 + 0.6) / 1.6);
            let r = (3.9 + 1.6 * (t * 17.0 - i as f32).sin()) * a;
            self.glow(p, 11.0, 11.0, mid, a);
            self.star(p, r * 1.32, t * 0.55, light, a);
            self.star(p, r * 0.76, t * 0.55, 0xffffff, a);
        }
    }

    unsafe fn meteors(&self, t: f32) {
        let span = self.cx.min(82.0);
        for i in 0..11 {
            let f = (t - (i * 7 % 11) as f32 * 0.062) / 0.38;
            if !(0.0..1.0).contains(&f) { continue; }
            let x = (i as f32 / 5.0 - 1.0) * (span - 21.0);
            let (dark, bright, light) = self.palette(x);
            let path = |u: f32| self.at(x + 25.0 - 51.0 * u, 2.0 + (28.0 + (i * 11 % 16) as f32) * u);
            let k = agent_ease(f / 0.2) * agent_ease((1.0 - f) / 0.36);
            for j in 0..14 {
                let tail = f - j as f32 * 0.036;
                if tail <= 0.0 { break; }
                let a = path(tail);
                let b = path((tail - 0.036).max(0.0));
                let d = 1.0 - j as f32 / 14.0;
                self.line(a, b, 4.4 * d, dark, 0.32 * k * d);
                self.line(a, b, 1.75 * d, bright, k * d);
                self.line(a, b, 0.82 * d, light, k * d);
            }
            let c = path(f);
            self.glow(c, 8.0, 8.0, bright, k);
            self.star(c, if i % 3 == 0 { 5.5 } else { 3.2 } * k, 0.23, 0xffffff, k);
        }
    }

    unsafe fn bloom(&self, t: f32, k: f32) {
        use std::f32::consts::{PI, TAU};
        let c = self.at(0.0, 23.0 * k);
        for layer in 0..2 {
            let inner = layer == 1;
            for i in 0..8 {
                let a = TAU * (i as f32 + 0.5 * layer as f32) / 8.0 + t * if inner { -1.85 } else { 1.65 };
                let (sn, cs) = a.sin_cos();
                let (dark, mid, light) = self.palette(cs);
                let open = k * agent_ease((t - 0.15 * layer as f32 - i as f32 * 0.013) / 0.32);
                if open < 0.01 { continue; }
                let petal = |u: f32, sign: f32| {
                    let along = open * u * if inner { 12.5 } else { 20.0 };
                    let across = open * (PI * u).sin() * sign * if inner { 2.9 } else { 4.9 };
                    pt(c.x + along * cs - across * sn, c.y + along * sn + across * cs)
                };
                let petal_points: [Ponto; 16] = std::array::from_fn(|j| {
                    if j <= 8 { petal(j as f32 / 8.0, 1.0) } else { petal((16 - j) as f32 / 8.0, -1.0) }
                });
                self.br.SetColor(&agent_color(if inner { mid } else { dark }, 0.82 * open));
                poligono(self.rt, self.br, &petal_points);
                for j in 0..16 {
                    self.line(petal_points[j], petal_points[(j + 1) % 16], 0.88, if inner { 0xffffff } else { light }, open);
                }
                self.line(c, petal(0.84, 0.0), 1.2, light, open);
            }
        }
        self.glow(c, 14.0, 14.0, 0xfff7cb, k);
        self.star(c, 7.0 * k, -t, 0xffffff, k);
        for side in [-1.0, 1.0] {
            let (_, mid, light) = self.palette(side);
            for i in 0..5 {
                let u = (t * 1.3 + i as f32 * 0.2).fract();
                let x = 24.0 + 32.0 * u;
                let y = 25.0 + (u * TAU + i as f32 * 1.7).cos() * 10.0;
                let p = self.at(side * x, y);
                let power = (PI * u).sin() * k;
                self.dot(p, 2.4 * power, mid, power);
                self.star(p, 3.7 * power, u, light, power);
            }
        }
    }

    unsafe fn fireworks(&self, t: f32) {
        use std::f32::consts::TAU;
        for (side, delay, size) in [(-1.0, 0.0, 15.5), (1.0, 0.14, 16.0), (0.0, 0.27, 20.0)] {
            let u = (t - delay) / 0.73;
            if !(0.0..1.0).contains(&u) { continue; }
            let (dark, mid, light) = self.palette(side);
            let x = side * self.cx.min(78.0) * 0.52;
            let launch = |p: f32| self.at(x * p, 1.0 + 21.0 * p * p);
            if u < 0.28 {
                let f = u / 0.28;
                let p = launch(f);
                self.line(launch((f - 0.44).max(0.0)), p, 1.5, light, f);
                self.glow(p, 8.0, 8.0, mid, f);
                self.dot(p, 2.2, 0xffffff, f);
                continue;
            }
            let f = (u - 0.28) / 0.72;
            let c = launch(1.0);
            self.glow(c, size * 1.4, size * 1.4, dark, (1.0 - f).powi(2));
            self.star(c, 10.0 * (1.0 - f).powi(3), f, 0xffffff, 1.0 - f);
            for i in 0..18 {
                let (sn, cs) = (TAU * i as f32 / 18.0 + delay).sin_cos();
                let ray = |a: f32| {
                    let distance = size * (1.0 - (1.0 - a).powi(3)) * if i % 2 == 0 { 1.0 } else { 0.68 };
                    pt(c.x + cs * distance, c.y + sn * distance + 8.5 * a * a)
                };
                let end = ray(f);
                let alpha = agent_ease((1.0 - f) / 0.62);
                self.line(ray((f - 0.18).max(0.0)), end, 1.3, mid, alpha);
                self.dot(end, 1.1, if i % 3 == 0 { 0xffffff } else { light }, alpha);
            }
        }
    }

    unsafe fn ripple(&self, t: f32) {
        let (_, mid, light) = self.palette(1.0);
        let (dark, other, _) = self.palette(-1.0);
        let drop = |y: f32, r: f32| {
            let p = self.at(0.0, y);
            self.glow(p, 2.5 * r, 2.5 * r, mid, 0.78);
            self.dot(p, r, other, 1.0);
            self.dot(pt(p.x + 0.18 * r, p.y + 0.18 * r), 0.75 * r, mid, 1.0);
            self.dot(pt(p.x - 0.28 * r, p.y - 0.33 * r), 0.28 * r, 0xffffff, 1.0);
        };
        if t < 0.32 {
            let f = t / 0.32;
            drop(3.0 + 27.0 * f.powi(2), 5.6 * agent_ease(f * 2.0));
            return;
        }
        let f = (t - 0.32) / 0.68;
        let c = self.at(0.0, 30.0);
        self.glow(c, 56.0, 13.0, dark, 0.74 * (1.0 - f));
        for i in 0..3 {
            let u = (f - 0.16 * i as f32) / (1.0 - 0.16 * i as f32);
            if u <= 0.0 { continue; }
            let r = 3.0 + (self.cx.min(67.0) - 3.0) * (1.0 - (1.0 - u).powi(2));
            for (d, color, power) in [(4.0, dark, 0.38), (1.6, if i == 1 { other } else { mid }, 1.0), (0.7, light, 0.94)] {
                self.br.SetColor(&agent_color(color, (1.0 - u) * power));
                self.rt.DrawEllipse(&ell(c, r, r * 0.21), self.br, d, None);
            }
        }
        let jump = (f / 0.7).min(1.0);
        drop(30.0 - 78.0 * jump * (1.0 - jump), 4.3 * (1.0 - jump));
        for side in [-1.0, 1.0] {
            for i in 0..5 {
                let u = (f * 1.55 - i as f32 * 0.055).clamp(0.0, 1.0);
                let p = self.at(side * u * (16.0 + 7.0 * i as f32), 30.0 - (90.0 - 12.0 * i as f32) * u * (1.0 - u));
                self.dot(p, 1.7 * (1.0 - u), self.palette(side).2, 1.0 - u);
            }
        }
    }

    unsafe fn aurora(&self, ms: f32) {
        let (rt, br, w, h) = (self.rt, self.br, self.cx * 2.0, self.h);
        let (left, right) = (self.left, self.right);
        let radius = s().rb.x.clamp(0.0, h * 0.5);
        let inset = if notch() { s().rt.x.max(0.0) } else { 0.0 };
        let head = ((ms - 70.0) / 690.0).clamp(0.0, 1.0);
        let gather = agent_ease((ms - 600.0) / 540.0);
        let pulse = agent_ease((ms - 630.0) / 160.0) * (1.0 - agent_ease((ms - 805.0) / 450.0));
        let lift = agent_ease((ms - 1110.0) / 400.0);
        let center = pt(w * 0.5, h + 16.0 - 14.0 * lift);
        for side in [-1.0, 1.0] {
            let (deep, bright, tip) = self.palette(side);
            let path = |t, strand| command_ribbon(w, h, inset, radius, side, t, strand, ms * 0.006);
            let power = agent_ease(head / 0.18) * (1.0 - gather);
            if power > 0.0 {
                let point = path(head, 0.0);
                self.glow(point, 19.0, 12.0, bright, 0.76 * power);
                for strand in [-1.0f32, 1.0, 0.0] {
                    let end = head - 0.065 * strand.abs() * (1.0 - head);
                    let start = (end - 0.80).max(gather);
                    if end <= start { continue; }
                    let mut prev = path(start, strand);
                    for j in 1..=36 {
                        let f = j as f32 / 36.0;
                        let p = path(start + (end - start) * f, strand);
                        let k = power * agent_ease(f * 1.3);
                        if strand == 0.0 {
                            self.line(prev, p, 8.0, deep, 0.13 * k);
                            self.line(prev, p, 3.5, bright, 0.42 * k);
                            self.line(prev, p, 1.45, tip, k);
                        } else {
                            self.line(prev, p, 1.1, if strand < 0.0 { bright } else { tip }, k * 0.76);
                        }
                        prev = p;
                    }
                }
                command_star(rt, br, point, 4.3 * power, side * 0.25, agent_color(0xffffff, power));
            }
            if pulse > 0.0 {
                self.glow(pt(center.x + side * 7.0, center.y), 32.0, 15.0, deep, 0.78 * pulse);
                self.glow(pt(center.x + side * 9.0, center.y), 45.0, 2.4, bright, pulse);
            }
            for i in 0..8 {
                let delay = (i * 5 % 8) as f32 * 30.0;
                let t = (ms - 709.0 - delay) / 610.0;
                if !(0.0..1.0).contains(&t) { continue; }
                let spread = 1.0 - (1.0 - t).powi(3);
                let x = (13.0 + (i * 17 % 41) as f32) * spread;
                let y = ((i * 11 % 27) as f32 - 10.0) * spread + 5.0 * t * t;
                let p = pt(w * 0.5 + side * x, h + 16.0 + y);
                let k = agent_ease(t / 0.23) * (1.0 - agent_ease((t - 0.24) / 0.76));
                if i % 3 == 0 {
                    command_star(rt, br, p, 3.4 * k, side * (t - 0.5), agent_color(tip, k));
                } else {
                    br.SetColor(&agent_color(if i % 2 == 0 { bright } else { 0xffffff }, k));
                    rt.FillEllipse(&ell(p, k, k), br);
                }
            }
        }
        let size = agent_ease((ms - 615.0) / 190.0) * (1.0 - lift);
        if size > 0.0 {
            let angle = -0.72 + 0.72 * agent_ease((ms - 615.0) / 450.0) + lift * 1.57;
            let r = (8.0 + 5.0 * pulse) * size;
            let accent = if left && right { 0xffc2fa } else { self.palette(1.0).1 };
            self.glow(center, 1.9 * r, 1.3 * r, accent, 0.9 * size);
            command_star(rt, br, center, r, angle, agent_color(accent, size));
            command_star(rt, br, center, r * 0.81, angle, agent_color(0xffffff, size));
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
                k.min(1.0 - agent_ease(ms / 150.0) + agent_ease((ms - 1490.0) / 160.0))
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
                let effect = if photo { CommandEffect::preview() } else { self.arrivals.deck.current.unwrap_or(CommandEffect::Aurora) };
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
        assert_eq!(arrivals.frame(400.0 + ARRIVAL_MS), [None, Some(1040.0)]);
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
    fn ribbons_follow_the_lower_corners_and_meet_at_one_star() {
        for (w, h, inset, radius) in [(112.0, 22.0, 0.0, 11.0), (150.0, 22.0, 0.0, 11.0), (208.0, 28.0, 6.0, 9.0), (184.0, 24.0, 0.0, 6.0)] {
            for side in [-1.0, 1.0] {
                for strand in [-1.0, 0.0, 1.0] {
                    let mut last = w;
                    for i in 0..=100 {
                        let p = command_ribbon(w, h, inset, radius, side, i as f32 / 100.0, strand, i as f32 * 0.07);
                        let distance = (p.x - w * 0.5) * side;
                        assert!((0.0..=last).contains(&distance));
                        assert!((h - radius..=h + 26.0).contains(&p.y));
                        if distance <= w * 0.5 - inset - radius { assert!(p.y > h); }
                        last = distance;
                    }
                    let end = command_ribbon(w, h, inset, radius, side, 1.0, strand, 0.0);
                    assert!((end.x - w * 0.5).abs() < 0.001 && (end.y - h - 16.0).abs() < 0.001);
                }
            }
        }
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
