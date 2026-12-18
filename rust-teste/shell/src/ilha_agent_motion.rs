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
    Keyboard,
    Queue,
    Clipboard,
    Scanner,
    Code,
    Submit,
    Stream,
}

impl CommandEffect {
    const ALL: [Self; 9] = [
        Self::Terminal, Self::Message, Self::Keyboard, Self::Queue, Self::Clipboard, Self::Scanner, Self::Code, Self::Submit, Self::Stream,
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
struct ReceiptMotion {
    appear: f32,
    send: f32,
    read: f32,
    retract: f32,
    input: Ponto,
    size: f32,
}

impl ReceiptMotion {
    fn at(effect: CommandEffect, ms: f32) -> Self {
        use CommandEffect::*;
        let appear = agent_ease((ms - 90.0) / 240.0);
        let send = agent_ease((ms - 890.0) / 420.0);
        let read = agent_ease((ms - 1190.0) / 150.0);
        let retract = agent_ease((ms - 1620.0) / 230.0);
        let origin = match effect {
            Message => -42.0,
            Clipboard => 40.0,
            Queue => -22.0,
            Terminal | Code | Keyboard | Scanner | Submit | Stream => 0.0,
        };
        let x = origin * (1.0 - send) + (1.0 - appear) * origin * 0.55;
        let y = 36.0 + 7.0 * (1.0 - appear) - 26.0 * send + 4.5 * (std::f32::consts::PI * send).sin() * (origin / 42.0).abs();
        let size = appear * (1.0 - send.powi(2));
        Self { appear, send, read, retract, input: pt(x, y), size }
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

    unsafe fn rim(&self, c: Ponto, w: f32, h: f32, radius: f32, alpha: f32) {
        let (_, a, _) = self.palette(-1.0);
        let (_, b, _) = self.palette(1.0);
        let shape = comum::rr(around(c.x, c.y, w, h), radius, radius);
        self.panel(c, w, h, radius, 0x0c1224, alpha);
        if let Some(brush) = degrade(self.rt, pt(c.x - w * 0.5, c.y), pt(c.x + w * 0.5, c.y),
            &[(0.0, agent_color(a, alpha)), (0.5, agent_color(0xfffaff, alpha)), (1.0, agent_color(b, alpha))]) {
            self.rt.DrawRoundedRectangle(&shape, &brush, 1.25, None);
        }
    }

    unsafe fn draw(&self, effect: CommandEffect, ms: f32) {
        let motion = ReceiptMotion::at(effect, ms);
        if motion.appear <= 0.0 || motion.retract >= 1.0 { return; }
        self.rt.PushAxisAlignedClip(&rf(-32.0, self.h, self.cx * 2.0 + 32.0, self.h + 55.0), D2D1_ANTIALIAS_MODE_ALIASED);
        if motion.size > 0.02 {
            self.prompt(effect, ms, motion);
        }
        self.receiver(ms, motion);
        self.rt.PopAxisAlignedClip();
    }

    unsafe fn receiver(&self, ms: f32, m: ReceiptMotion) {
        let k = m.appear * (1.0 - m.retract);
        let impact = agent_ease((ms - 1110.0) / 135.0) - agent_ease((ms - 1245.0) / 260.0);
        let y = -9.0 + 19.5 * k + 2.2 * impact;
        let x = m.input.x * 0.16;
        let p = |dx, dy| self.at(x + dx, y + dy);
        let c = p(0.0, 0.0);
        let blink = agent_ease((ms - 1060.0) / 75.0) - agent_ease((ms - 1135.0) / 60.0);
        let gaze = m.input.x * 0.032;
        for side in [-1.0, 1.0] {
            let (deep, bright, tip) = self.palette(side);
            let reach = 16.0 + 34.0 * impact;
            self.glow(p(side * 9.0, 0.0), reach, 12.0, deep, (0.44 + 0.46 * impact) * k);
            self.line(p(side * 8.0, -8.0), p(side * 8.0, -16.0), 2.0, bright, k);
            self.panel(p(side * 15.2, 0.0), 4.5, 8.2, 2.25, deep, k);
            self.panel(p(side * 15.8, -0.4), 2.3, 5.5, 1.1, tip, k);
            let hand = p(side * (12.5 + 5.5 * (1.0 - m.send)), 7.5 + 5.0 * (1.0 - m.send));
            self.line(p(12.0 * side, 4.0), hand, 2.0, bright, k);
            self.panel(hand, 6.7, 4.5, 2.2, bright, k);
            self.panel(pt(hand.x, hand.y - 0.8), 5.9, 2.1, 1.0, tip, k);
            if impact > 0.0 {
                let burst = agent_ease((ms - 1110.0) / 395.0);
                for dy in [-1.0, 0.0, 1.0] {
                    let d = 22.0 + 14.0 * burst;
                    let length = 6.0 * impact;
                    self.line(p(side * d, dy * 6.0), p(side * (d + length), dy * 8.0), 1.75, tip, impact);
                }
            }
        }
        self.rim(c, 28.0 + 2.0 * impact, 16.0 - impact, 7.3, k);
        for side in [-1.0, 1.0] {
            let (_, bright, tip) = self.palette(side);
            let eye = p(side * 5.0 + gaze, 0.9 - m.send);
            self.glow(eye, 6.0, 6.0, bright, 0.6 * k);
            self.panel(eye, 3.6, 5.8 - 4.6 * blink, 1.8, tip, k * (1.0 - m.read));
        }
        if m.read > 0.0 {
            for i in -1..=1 {
                let wave = ((ms - 1270.0) * 0.017 - i as f32 * 1.4).sin();
                let q = p(i as f32 * 6.2, -1.6 * wave);
                self.dot(q, 1.9 + 0.32 * wave, self.palette(i as f32).2, k * m.read);
            }
        }
    }

    unsafe fn prompt(&self, effect: CommandEffect, ms: f32, m: ReceiptMotion) {
        use CommandEffect::*;
        let k = m.size;
        let c = self.at(m.input.x, m.input.y);
        let p = |x: f32, y: f32| pt(c.x + k * x, c.y + k * y);
        let (deep, primary, ink) = self.palette(-1.0);
        let (_, accent, pale) = self.palette(1.0);
        let press = agent_ease((ms - 695.0) / 115.0) - agent_ease((ms - 830.0) / 120.0);
        let typing = ((ms - 250.0) / 550.0).clamp(0.0, 1.0);
        let panel = |x, y, w, h, r, rgb| self.panel(p(x, y), w * k, h * k, r * k, rgb, k);
        let rim = |x, y, w, h, r| self.rim(p(x, y), w * k, h * k, r * k, k);
        let line = |x, y, xx, yy, d, rgb| self.line(p(x, y), p(xx, yy), d * k, rgb, k);
        let dot = |x, y, r, rgb| self.dot(p(x, y), r * k, rgb, k);
        let chevron = |x: f32, y: f32, d: f32, color| {
            for side in [-1.0, 1.0] {
                line(x, y + 3.5 * side, x + 4.0 * d, y, 1.8, color);
            }
        };
        let lines = |x: f32, y: f32, w: f32| {
            for (i, width) in [1.0, 0.68].into_iter().enumerate() {
                let yy = y + i as f32 * 5.0;
                let amount = agent_ease(typing * 2.0 - i as f32);
                if amount > 0.0 {
                    line(x, yy, x + width * w * amount, yy, 2.1, if i == 0 { 0xffffff } else { pale });
                }
            }
        };
        let send = |x, y: f32| {
            let r = 7.0 - 1.4 * press;
            dot(x, y, r, if press > 0.5 { 0xffffff } else { accent });
            let h = r * 0.42;
            line(x, y + h, x, y - h, 1.6, 0x091127);
            for side in [-1.0, 1.0] {
                line(x, y - h, x + side * h, y, 1.6, 0x091127);
            }
        };
        self.glow(c, 37.0 * k, 17.0 * k, deep, 0.62 * k);
        match effect {
            Terminal => {
                rim(0.0, 0.0, 54.0, 23.0, 5.5);
                for (i, rgb) in [0xff847a, 0xffcf72, 0x6ceabc].into_iter().enumerate() {
                    dot(-21.0 + i as f32 * 4.6, -6.7, 1.35, rgb);
                }
                line(-26.0, -3.0, 26.0, -3.0, 0.8, 0x4b5165);
                chevron(-21.0, 3.7, 1.0, ink);
                let mut x = -12.0;
                for (i, length) in [9.0, 7.0, 5.0].into_iter().enumerate() {
                    let a = agent_ease(typing * 3.0 - i as f32);
                    if a > 0.0 {
                        line(x, 4.0, x + a * length, 4.0, 2.6, if i == 1 { pale } else { primary });
                        x += (length + 4.0) * a;
                    }
                }
                panel(x, 4.0, 1.7, 7.0, 0.6, 0xffffff);
            }
            Message => {
                let tail = [p(-15.0, 6.0), p(-17.0, 14.0), p(-7.0, 8.0)];
                self.br.SetColor(&agent_color(primary, k));
                poligono(self.rt, self.br, &tail);
                rim(0.0, 0.0, 43.0, 20.0, 9.0);
                for i in -1..=1 {
                    let wave = (ms * 0.013 - i as f32 * 1.4).sin();
                    dot(i as f32 * 8.0, -1.6 * wave, 2.2 + 0.38 * wave, if i == 0 { 0xffffff } else { self.palette(i as f32).2 });
                }
                for i in 0..2 {
                    let x = 27.0 + i as f32 * 6.0 + 3.0 * typing;
                    chevron(x, -3.0 - 3.5 * typing, 1.0, pale);
                }
            }
            Keyboard => {
                rim(0.0, 0.0, 64.0, 23.0, 5.0);
                for row in 0..3 {
                    for col in 0..7 {
                        if row == 2 && (1..6).contains(&col) { continue; }
                        let hit = row * 7 + col == (typing * 14.0) as i32 && typing < 1.0;
                        let wide = row == 2 && col == 6;
                        let x = if wide { -5.0 } else { -26.0 + col as f32 * 5.6 };
                        panel(x, row as f32 * 5.8 - 5.8 + if hit { 1.1 } else { 0.0 }, if wide { 31.5 } else { 4.1 },
                            3.7, 0.8, if hit { 0xffffff } else if wide { primary } else { 0x949fbf });
                    }
                }
                let y = 2.0 * press;
                panel(21.5, 0.0, 14.8, 15.5, 3.0, deep);
                panel(21.5, y - 1.2, 14.8, 13.0, 3.0, if press > 0.5 { 0xffffff } else { pale });
                line(25.0, y - 4.0, 25.0, y + 0.5, 1.6, 0x141932);
                line(25.0, y + 0.5, 18.0, y + 0.5, 1.6, 0x141932);
                chevron(21.0, y + 0.5, -1.0, 0x141932);
            }
            Queue => {
                for i in (0..3).rev() {
                    let f = i as f32;
                    let offset = (1.0 - m.send) * f;
                    let x = 17.0 * offset;
                    let y = 3.0 * offset;
                    rim(x, y, 31.0, 17.0, 4.0);
                    dot(x - 10.0, y, 2.1, if i == 0 { primary } else { pale });
                    lines(x - 5.0, y - 2.5, 15.0);
                }
            }
            Clipboard => {
                rim(0.0, 1.0, 23.0, 25.0, 4.0);
                panel(0.0, -11.0, 12.0, 5.5, 2.0, ink);
                lines(-7.0, -4.0, 14.0);
                line(-7.0, 6.0, -1.0, 6.0, 1.8, primary);
                let x = -24.0 - 22.0 * typing;
                panel(x, 1.0, 31.0, 14.0, 4.0, 0x111a32);
                chevron(x - 11.0, 1.0, 1.0, ink);
                line(x - 3.0, 1.0, x + 7.0, 1.0, 2.2, pale);
                panel(x + 10.0, 1.0, 1.6, 6.0, 0.6, 0xffffff);
            }
            Scanner => {
                rim(0.0, 0.0, 41.0, 23.0, 4.0);
                for (i, width) in [23.0, 13.0, 27.0].into_iter().enumerate() {
                    let y = i as f32 * 6.2 - 6.2;
                    line(-14.0, y, width - 14.0, y, 2.1, if typing * 3.0 > i as f32 { ink } else { 0x636d8f });
                }
                for side in [-1.0, 1.0] {
                    for dy in [-1.0, 1.0] {
                        line(25.0 * side, 13.0 * dy, 25.0 * side, 8.0 * dy, 1.7, accent);
                        line(25.0 * side, 13.0 * dy, 20.0 * side, 13.0 * dy, 1.7, accent);
                    }
                }
                let scan = -9.0 + 18.0 * typing;
                self.glow(p(0.0, scan), 31.0 * k, 7.0 * k, primary, k);
                line(-24.0, scan, 24.0, scan, 1.5, 0xffffff);
            }
            Code => {
                let gap = 9.0 + 10.0 * (1.0 - typing);
                for side in [-1.0, 1.0] {
                    let color = self.palette(side).2;
                    for dy in [-1.0, 1.0] {
                        line(side * gap, dy * 7.0, side * (gap + 7.0), 0.0, 2.7, color);
                    }
                    let x = side * (gap + 15.0);
                    line(x, -10.0, x, 10.0, 1.5, primary);
                    for dy in [-1.0, 1.0] {
                        line(x, dy * 10.0, x - 4.0 * side, dy * 10.0, 1.5, primary);
                    }
                }
                line(-3.0, 8.0, 3.0, -8.0, 2.7, 0xffffff);
            }
            Submit => {
                rim(0.0, 0.0, 69.0, 21.0, 10.5);
                lines(-25.0, -2.5, 29.0);
                send(24.0, 0.0);
                let f = agent_ease((ms - 370.0) / 410.0);
                let x = 42.0 - 17.0 * f;
                let y = 6.0 - 5.0 * f;
                let cursor = [p(x, y), p(x + 2.5, y + 11.5), p(x + 5.2, y + 8.2), p(x + 8.1, y + 12.6),
                    p(x + 10.5, y + 11.0), p(x + 7.4, y + 6.8), p(x + 11.4, y + 6.2)];
                self.br.SetColor(&agent_color(0xffffff, k));
                poligono(self.rt, self.br, &cursor);
                for (a, b) in cursor.iter().zip(cursor.iter().cycle().skip(1)) {
                    self.line(*a, *b, 0.9 * k, 0x101329, k);
                }
            }
            Stream => {
                for side in [-1.0, 1.0] {
                    let (_, bright, tip) = self.palette(side);
                    let x = side * 47.0;
                    rim(x, 0.0, 22.0, 17.0, 4.0);
                    chevron(x - 6.0, 0.0, 1.0, tip);
                    line(x, 3.0, x + 5.0, 3.0, 1.8, 0xffffff);
                    line(x - side * 11.0, 0.0, side * 9.0, 0.0, 1.0, bright);
                    for i in 0..3 {
                        let f = (ms * 0.0026 + i as f32 / 3.0).fract();
                        let d = (35.0 - 26.0 * f) * side;
                        panel(d, 0.0, 4.7, 3.7, 1.0, tip);
                    }
                    for i in -1..=1 {
                        line(8.0 * side, i as f32 * 4.0, 11.0 * side, i as f32 * 4.0, 1.5, pale);
                        line(i as f32 * 4.0, 8.0 * side, i as f32 * 4.0, 11.0 * side, 1.5, pale);
                    }
                }
                rim(0.0, 0.0, 17.0, 17.0, 3.0);
                panel(0.0, 0.0, 9.0, 9.0, 2.0, accent);
                dot(0.0, 0.0, 2.8 * typing, 0xffffff);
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
    fn all_commands_move_into_the_receiver_before_processing() {
        for effect in CommandEffect::ALL {
            let ready = ReceiptMotion::at(effect, 800.0);
            assert_eq!(ready.size, 1.0);
            assert_eq!(ready.read, 0.0);
            let mut last = 1.0;
            for ms in (890..=1310).step_by(10) {
                let m = ReceiptMotion::at(effect, ms as f32);
                assert!(m.size <= last);
                assert!(m.input.x.abs() <= ready.input.x.abs());
                assert!((10.0..=39.0).contains(&m.input.y));
                last = m.size;
            }
            let received = ReceiptMotion::at(effect, 1400.0);
            assert_eq!(received.input.x, 0.0);
            assert_eq!(received.input.y, 10.0);
            assert_eq!(received.size, 0.0);
            assert_eq!(received.read, 1.0);
            assert_eq!(ReceiptMotion::at(effect, ARRIVAL_MS as f32).retract, 1.0);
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
