const CODEX_COR: Cor = Cor { r: 0.67, g: 0.74, b: 1.0, a: 1.0 };
const PEEK_CLAUDE: u16 = 0xC1AD;
const PEEK_CODEX: u16 = 0xC0DE;
static FIM_VISTO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq)]
enum Gesto {
    Trabalha,
    Paired(bool),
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
    if codex { 10.75 * p } else { 16.0 * p }
}

unsafe fn cloud_display(dc: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, center: Ponto, unit: f32, cue: AgentCue) {
    use AgentAct::*;
    let k = cue.weight;
    if k <= 0.0 { return; }
    let point = |x: f32, y: f32| pt(center.x + x * unit, center.y + y * unit);
    let ink = 0x101339;
    let line = |x, y, xx, yy, w: f32, color| {
        br.SetColor(&agent_color(color, k));
        dc.DrawLine(point(x, y), point(xx, yy), br, unit * w, redondo().as_ref());
    };
    let dot = |x, y, r: f32, color| {
        br.SetColor(&agent_color(color, k));
        dc.FillEllipse(&ell(point(x, y), unit * r, unit * r), br);
    };
    let beat = cue.phase(5.0);
    match cue.act {
        Headphones => {
            for i in -2..=2 {
                let x = i as f32 * 2.11;
                let h = 0.55 + 2.93 * (beat + 0.68 * x).cos().abs();
                line(x, -h, x, h, 1.48, ink);
            }
        }
        Drums => {
            let r = (cue.progress * 6.0).fract() * 5.2;
            for radius in [r, r + 2.6] {
                if radius > 5.7 { continue; }
                br.SetColor(&agent_color(ink, k * (1.0 - radius / 6.0)));
                dc.DrawEllipse(&ell(center, radius * unit, radius * unit), br, 1.24 * unit, None);
            }
            dot(0.0, 0.0, 1.4, 0xffeeac);
        }
        Keys => {
            let dy = beat.sin() * 0.58;
            for (x, y) in [(-2.2, 2.67 + dy), (3.04, 1.65 + dy)] {
                line(x, y, x, y - 5.2, 1.22, ink);
                dot(x - 1.0, y, 1.58, ink);
            }
            line(-2.2, -2.53 + dy, 3.04, -3.55 + dy, 1.74, ink);
        }
        Stereo => {
            for row in -1..=1 {
                for col in -1..=1 {
                    let phase = beat + (col + row * 3) as f32 * 0.8;
                    let color = if phase.sin() > 0.18 { 0xfff4b2 } else { ink };
                    dot(col as f32 * 3.1, row as f32 * 3.1, 1.0 + 0.21 * phase.cos(), color);
                }
            }
        }
        Reading => {
            let split = 1.0 + 0.56 * beat.sin();
            for d in [-1.0, 1.0] {
                for y in [-2.1, 2.1] { line(d * (split + 0.96), y, d * (split + 3.3), 0.0, 1.24, ink); }
            }
            line(0.71, -2.96, -0.71, 2.96, 1.14, ink);
        }
        Coffee => {
            pixel_heart(dc, br, center, unit * (1.02 + 0.19 * beat.cos()), k);
        }
        Game => {
            let frame = if beat.cos() > 0.0 { 0x41 } else { 0x22 };
            let rows = [0x22u8, 0x14, 0x3e, 0x6b, 0x7f, 0x55, frame];
            br.SetColor(&agent_color(ink, k));
            for (y, row) in rows.into_iter().enumerate() {
                for x in 0..7 {
                    if row & (1 << x) != 0 {
                        let p = point((x as f32 - 3.5) * 1.33, (y as f32 - 3.5) * 1.12);
                        dc.FillRectangle(&rf(p.x, p.y, p.x + 1.43 * unit, p.y + 1.22 * unit), br);
                    }
                }
            }
        }
        Camera => {
            let flash = cue.phase(2.0).cos().max(0.0).powi(8);
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    let a = 4.0 - flash;
                    line(x * a, y * a, x * (a - 1.7), y * a, 1.0, ink);
                    line(x * a, y * a, x * a, y * (a - 1.7), 1.0, ink);
                }
            }
            dot(0.0, 0.0, 1.37 + flash * 0.83, if flash > 0.48 { 0xffffff } else { ink });
        }
        _ => {}
    }
}

unsafe fn pixel_heart(dc: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, c: Ponto, unit: f32, alpha: f32) {
    br.SetColor(&agent_color(0xff3869, alpha));
    for (x, y, w, h) in [(-3.0, -3.0, 2.5, 2.0), (0.5, -3.0, 2.5, 2.0), (-4.0, -2.0, 8.0, 2.4),
        (-3.0, 0.0, 6.0, 1.3), (-2.0, 1.0, 4.0, 1.3), (-1.0, 2.0, 2.0, 1.3)] {
        dc.FillRectangle(&rf(c.x + x * unit, c.y + y * unit, c.x + (x + w) * unit, c.y + (y + h) * unit), br);
    }
    br.SetColor(&agent_color(0xffb8cf, alpha));
    dc.FillRectangle(&rf(c.x - 2.6 * unit, c.y - 2.0 * unit, c.x - 1.1 * unit, c.y - 0.7 * unit), br);
}

unsafe fn codex_cloud(dc: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, center: Ponto, size: f32, pose: &AgentPose) {
    let mut old = mat::ident();
    if pose.tilt != 0.0 {
        dc.GetTransform(&mut old);
        dc.SetTransform(&mat::mul(&mat::rot(pose.tilt, center.x, center.y), &old));
    }
    let unit = size / 16.0;
    let ux = unit * (1.0 + 0.55 * pose.squash);
    let uy = unit * (1.0 - pose.squash);
    let point = |x: f32, y: f32| pt(center.x + x * ux, center.y + y * uy);
    let blue = degrade(dc, point(-1.0, -8.0), point(1.0, 8.0), &[
        (0.0, agent_color(0xc4c5ff, 1.0)),
        (0.52, agent_color(0x89a5ff, 1.0)),
        (1.0, agent_color(0x475bf3, 1.0)),
    ]);
    br.SetColor(&agent_color(0x899eff, 1.0));
    for (x, y, r) in [(-1.1, -3.7, 4.15), (2.9, -2.85, 4.0), (3.45, 1.6, 4.3),
        (0.6, 3.65, 4.2), (-3.1, 2.8, 3.9), (-3.65, -1.1, 4.3), (0.0, 0.0, 6.6)] {
        let bubble = ell(point(x, y), r * ux, r * uy);
        if let Some(fill) = &blue {
            dc.FillEllipse(&bubble, fill);
        } else {
            dc.FillEllipse(&bubble, br);
        }
    }
    let style = redondo();
    let eye = |x: f32, y: f32| point(x + pose.gaze, y - 0.33 * pose.wave);
    let stroke = (1.32 * unit).max(1.0);
    if pose.scan > 0.0 {
        let y = 6.1 - pose.sweep * 12.2;
        let half = (44.0 - y * y).sqrt();
        for (width, opacity) in [(3.2, 0.24), (1.0, 0.98)] {
            br.SetColor(&agent_color(0xafffff, pose.scan * opacity));
            dc.DrawLine(point(-half, y), point(half, y), br, width * unit, style.as_ref());
        }
    }
    let display = matches!(pose.cue.act, AgentAct::Headphones | AgentAct::Drums | AgentAct::Keys | AgentAct::Stereo
        | AgentAct::Reading | AgentAct::Coffee | AgentAct::Game | AgentAct::Camera);
    let normal = 1.0 - pose.thinking - pose.smile - if display { pose.cue.weight } else { 0.0 };
    if display {
        cloud_display(dc, br, center, unit, pose.cue);
    }
    if normal > 0.0 {
        let span = 2.1 * (1.0 - pose.blink);
        br.SetColor(&agent_color(0x080e27, normal));
        for y in [-span, span] {
            dc.DrawLine(eye(-3.65, y), eye(-2.0, 0.0), br, stroke, style.as_ref());
        }
        br.SetColor(&agent_color(0x080e27, normal * (1.0 - 0.38 * pose.pulse)));
        dc.DrawLine(eye(0.5, 2.1), eye(3.8, 2.1), br, stroke, style.as_ref());
    }
    if pose.thinking > 0.0 {
        for i in 0..3 {
            let bounce = (pose.beat - i as f32 * 1.23).sin().max(0.0).powi(2);
            let radius = unit * (0.95 + 0.36 * bounce);
            br.SetColor(&agent_color(0x080e27, pose.thinking * (0.65 + 0.35 * bounce)));
            dc.FillEllipse(&ell(point((i as f32 - 1.0) * 3.4, 0.85 - 2.15 * bounce), radius, radius), br);
        }
    }
    if pose.smile > 0.0 {
        br.SetColor(&agent_color(0x080e27, pose.smile));
        for x in [-2.92, 2.92] {
            for side in [-1.0, 1.0] {
                dc.DrawLine(eye(x + side * 1.38, 0.05), eye(x, -1.72), br, stroke, style.as_ref());
            }
        }
        for side in [-1.0, 1.0] {
            dc.DrawLine(eye(side * 1.38, 1.56), eye(0.0, 2.52), br, stroke * 0.82, style.as_ref());
        }
    }
    if pose.tilt != 0.0 {
        dc.SetTransform(&old);
    }
    if pose.orbit > 0.0 {
        let (sn, cs) = pose.angle.sin_cos();
        for (sign, rgb) in [(-1.0, 0xffdd83), (1.0, 0xb4ffff)] {
            let x = sign * 7.92 * cs;
            let y = sign * 5.25 * sn;
            let radius = pose.orbit * (1.15 + 0.27 * sn * sign);
            br.SetColor(&agent_color(rgb, pose.orbit));
            for (dx, dy) in [(radius, 0.0), (0.0, radius)] {
                dc.DrawLine(point(x - dx, y - dy), point(x + dx, y + dy), br, 0.98 * unit, style.as_ref());
            }
        }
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
        codex_cloud(dc, br, center, size, &AgentPose::default());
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
    cue: AgentCue,
    lift: f32,
    squash: f32,
    stride: f32,
    wave: f32,
    gaze: f32,
    blink: f32,
    pulse: f32,
    typing: f32,
    salute: f32,
    wink: f32,
    lens: f32,
    shades: f32,
    sweep: f32,
    thinking: f32,
    beat: f32,
    angle: f32,
    orbit: f32,
    scan: f32,
    tilt: f32,
    smile: f32,
}

const AGENT_LOOP: f64 = 48.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AgentAct {
    #[default]
    Classic,
    Headphones,
    Drums,
    Keys,
    Stereo,
    Reading,
    Coffee,
    Game,
    Camera,
    Rally,
    Heart,
    Duet,
    Finale,
}

#[derive(Clone, Copy, Default)]
struct AgentCue {
    act: AgentAct,
    progress: f32,
    weight: f32,
}

impl AgentCue {
    fn at(time: f64, paired: bool) -> Self {
        use AgentAct::*;
        let t = time.rem_euclid(AGENT_LOOP);
        let act = match (t / 3.0) as usize {
            4 => Headphones,
            5 => Drums,
            6 => Keys,
            7 => Stereo,
            8 => Reading,
            9 => Coffee,
            10 => Game,
            11 => Camera,
            12 if paired => Rally,
            13 if paired => Heart,
            14 if paired => Duet,
            15 if paired => Finale,
            12 => Game,
            13 => Headphones,
            14 => Camera,
            15 => Keys,
            _ => Classic,
        };
        let progress = (t.rem_euclid(3.0) / 3.0) as f32;
        let weight = agent_ease((progress - 0.04).min(0.96 - progress) / 0.1);
        Self { act, progress, weight }
    }

    fn phase(self, turns: f32) -> f32 {
        self.progress * turns * std::f32::consts::TAU
    }

    fn animate(self, pose: &mut AgentPose, codex: bool, side: f32) {
        use AgentAct::*;
        let k = self.weight;
        let beat = self.phase(5.0);
        pose.cue = self;
        pose.beat = beat;
        pose.pulse = 0.5 + 0.5 * beat.cos();
        pose.stride = beat.sin() * k;
        pose.gaze = k * 0.58 * self.phase(1.0).sin();
        pose.lift = if codex { 0.13 + 0.46 * self.phase(2.0).sin() } else { 0.32 * pose.stride.powi(2) };
        pose.squash = if codex { 0.0 } else { 0.036 * (1.0 - k) };
        match self.act {
            Headphones | Stereo | Duet => {
                pose.tilt = k * beat.sin() * if codex { -12.0 } else { 4.0 };
                pose.blink = pose.blink.max(k * (beat.cos() * 1.5).clamp(0.0, 1.0));
                if self.act == Duet {
                    pose.shades = if codex { 0.0 } else { k };
                    pose.sweep = self.progress;
                    pose.smile = if codex { k } else { 0.0 };
                    pose.wave = k * (0.5 + 0.5 * side * beat.cos());
                    pose.lift = k * 0.65 * (side * beat.cos()).max(0.0);
                }
            }
            Drums | Keys | Game => {
                pose.stride = self.phase(8.0).sin() * k;
                pose.gaze *= 1.5;
            }
            Coffee | Reading | Camera => {
                pose.stride *= 0.22;
                if self.act == Camera {
                    pose.wink = k * self.phase(2.0).cos().max(0.0).powi(8);
                }
            }
            Rally | Heart | Finale => {
                let reach = match self.act {
                    Rally => (side * self.phase(2.0).sin()).max(0.0).powi(4),
                    Heart => self.phase(2.0).sin().abs(),
                    _ => self.phase(3.0).cos().max(0.0),
                };
                pose.wave = k * reach;
                pose.gaze = k * side * 0.84;
                pose.lift = 0.62 * k * reach;
                pose.tilt = k * side * (reach - 0.55) * if codex { 18.0 } else { 5.0 };
                if self.act == Heart {
                    pose.smile = if codex { k } else { 0.0 };
                    pose.wink = k * self.phase(2.0).sin().max(0.0).powi(6);
                }
            }
            Classic => {}
        }
    }
}


fn agent_ease(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn agent_pose(codex: bool, gesture: Gesto, seconds: Option<f64>) -> AgentPose {
    use std::f32::consts::{PI, TAU};
    let mut pose = AgentPose::default();
    let Some(time) = seconds else { return pose };
    let cycle = time.rem_euclid(12.0) as f32;
    let phase = |beats: f32| TAU * (cycle * beats / 12.0).fract();
    let scene = |start: f32, end: f32, fade: f32| agent_ease((cycle - start).min(end - cycle) / fade);
    let blink = (cycle + if codex { 1.2 } else { 0.0 }).rem_euclid(4.0);
    pose.blink = (1.0 - ((blink - 2.7) / 0.095).abs()).max(0.0);
    if matches!(gesture, Gesto::Trabalha | Gesto::Paired(_)) {
        let cue = AgentCue::at(time, matches!(gesture, Gesto::Paired(_)));
        if cue.act != AgentAct::Classic {
            let side = if gesture == Gesto::Paired(true) { -1.0 } else { 1.0 };
            cue.animate(&mut pose, codex, side);
            return pose;
        }
    }
    match gesture {
        Gesto::Trabalha | Gesto::Paired(_) if codex => {
            pose.lift = 0.13 + 0.54 * phase(7.0).sin();
            pose.pulse = 0.5 + 0.5 * phase(11.0).sin();
            pose.gaze = 0.48 * phase(3.0).sin();
            pose.thinking = scene(0.3, 1.95, 0.24);
            pose.beat = phase(15.0);
            pose.orbit = scene(2.5, 4.3, 0.34) + scene(6.0, 7.7, 0.32);
            pose.angle = phase(10.0);
            pose.tilt = 16.0 * scene(4.4, 5.95, 0.35) * phase(8.0).sin();
            let roll = agent_ease((cycle - 6.38) / 0.93);
            if roll > 0.0 && roll < 1.0 {
                pose.tilt += 360.0 * roll;
            }
            pose.scan = scene(8.1, 9.9, 0.23);
            pose.sweep = ((cycle - 8.1) / 1.8).clamp(0.0, 1.0);
            pose.smile = scene(10.53, 11.66, 0.20);
            pose.tilt += 9.0 * pose.smile * phase(15.0).cos();
        }
        Gesto::Trabalha | Gesto::Paired(_) => {
            pose.typing = scene(1.83, 4.3, 0.28) + scene(7.05, 9.65, 0.28);
            pose.pulse = 0.5 + 0.5 * phase(33.0).cos();
            pose.salute = scene(0.18, 1.53, 0.24);
            pose.wink = scene(0.72, 1.08, 0.09);
            pose.lens = scene(4.63, 6.78, 0.32);
            pose.shades = scene(9.93, 11.81, 0.31);
            pose.sweep = agent_ease((cycle - 10.33) / 0.95);
            let beat = phase(14.0);
            let walk = 1.0 - pose.typing - pose.lens - pose.salute;
            pose.stride = beat.sin() * walk + phase(33.0).sin() * pose.typing;
            pose.lift = (0.42 - 0.24 * pose.typing) * pose.stride.powi(2);
            pose.squash = 0.036 * (2.0 * beat).cos();
            pose.gaze = 0.42 * (phase(3.0).sin() * 2.5).tanh();
            pose.gaze += pose.lens * 0.68 * phase(9.0).sin();
            pose.beat = phase(27.0);
            pose.tilt = 4.8 * pose.shades * beat.sin();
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
            if codex {
                pose.smile = pose.wave;
                pose.tilt = 14.0 * jump * (TAU * (t - 0.30) / 0.54).sin();
            } else {
                pose.wink = scene(0.48, 0.74, 0.07) * jump;
            }
            pose.blink = (PI * arc(0.82, 0.16) * 0.5).sin();
        }
        Gesto::Espia => pose.gaze = 0.78 * (phase(4.8).sin() * 2.0).tanh(),
    }
    pose
}

struct AgentSprite<'a> {
    dc: &'a ID2D1RenderTarget,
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

    unsafe fn prop(&self, pose: &AgentPose) {
        use AgentAct::*;
        let cue = pose.cue;
        let k = cue.weight;
        if k <= 0.0 { return; }
        let b = |x: f32, y: f32, w: f32, h: f32, rgb| {
            self.block(x * k, 5.0 + (y - 5.0) * k, w * k, h * k, rgb);
        };
        let beat = cue.phase(8.0).sin();
        let ink = 0x1a1831;
        match cue.act {
            Headphones => {
                b(-5.6, -0.38, 11.2, 0.94, ink);
                b(-4.7, -0.4, 9.4, 0.55, 0xffda70);
                for x in [-7.3, 5.3] {
                    b(x + 0.5, 0.35, 1.0, 4.0, ink);
                    b(x - 0.2, 2.25, 2.45, 4.0, ink);
                    b(x + 0.18, 2.72, 1.65, 3.0, 0x8c70ff);
                    b(x + 0.55, 3.25 + 0.57 * beat, 0.9, 1.25, 0x9feaff);
                }
            }
            Drums => {
                for side in [-1.0, 1.0] {
                    let x = side * 3.32;
                    let hit = (side * beat).max(0.0);
                    let y = 6.32 + 0.54 * hit;
                    b(x - 3.0, y, 6.0, 3.2, 0xb23155);
                    b(x - 2.6, y + 0.5, 5.2, 2.0, 0xff5171);
                    b(x - 3.1, y - 0.25, 6.2, 0.95, 0xffedb2);
                    for dx in [-1.9, 1.9] { b(x + dx - 0.32, y + 0.63, 0.66, 2.32, 0xffda79); }
                    for j in 0..5 {
                        let f = j as f32 / 4.0;
                        b(side * (6.7 - f * 3.4) - 0.52, 4.68 + f * (1.78 * hit - 0.38), 1.05, 0.9, 0xffdea9);
                    }
                }
            }
            Keys => {
                b(-6.36, 5.36, 12.72, 4.04, ink);
                let active = (cue.progress * 17.0).floor() as i32 % 7;
                for i in 0..7 {
                    let x = -5.8 + i as f32 * 1.67;
                    b(x, 5.8, 1.44, 3.0, if i == active { 0x5fe6ef } else { 0xfff6da });
                }
                for i in [1, 2, 4, 5, 6] { b(-6.3 + i as f32 * 1.67, 5.65, 0.92, 1.7, ink); }
            }
            Stereo => {
                b(-6.4, 4.95, 12.8, 4.9, 0x383454);
                b(-5.9, 5.35, 11.8, 4.0, 0x79749a);
                for x in [-3.68, 3.68] {
                    let r = 1.3 + 0.48 * pose.pulse;
                    b(x - r, 7.35 - r, r * 2.0, r * 2.0, ink);
                    b(x - 0.62, 6.74, 1.24, 1.24, 0xff89ce);
                }
                b(-1.35, 5.8, 2.7, 1.0, 0x81f8e2);
                b(-1.3, 7.64, 2.6, 1.1, ink);
            }
            Reading => {
                b(-5.85, 5.15, 11.7, 4.38, 0x318d8a);
                for x in [-5.44, 0.28] {
                    b(x, 4.55, 5.16, 4.24, 0xffedbb);
                    for y in [5.48, 6.78] { b(x + 0.56, y, 3.68, 0.55, 0xa68a71); }
                }
                let turn = cue.phase(2.0).cos();
                let edge = 4.8 * turn;
                b(edge.min(0.0), 4.45 - (1.0 - turn.abs()), edge.abs(), 4.4, 0xfff9df);
                b(-0.43, 4.85, 0.86, 4.58, 0x277471);
            }
            Coffee => {
                let y = 6.35 - 1.45 * cue.phase(1.0).sin().max(0.0);
                b(2.55, y + 0.28, 2.4, 2.34, 0xfdeaca);
                b(2.7, y + 0.9, 1.44, 1.04, 0xa95c42);
                b(-3.0, y, 6.0, 3.4, 0xfff2db);
                b(-2.48, y + 0.1, 4.96, 0.77, 0x6b3827);
                b(-0.73, y + 1.36, 1.46, 1.5, 0x18a28b);
                for i in 0..5 {
                    let f = (cue.progress * 2.3 + i as f32 * 0.2).fract();
                    let w = 1.15 * (1.0 - f);
                    b((f * 8.0 + pose.beat).sin(), y - 0.7 - 4.0 * f, w, w, 0xfff2e0);
                }
            }
            Game => {
                b(-5.4, 5.38, 10.8, 3.45, 0x312960);
                for x in [-5.8, 3.4] { b(x, 6.24, 2.4, 3.4, 0x53449b); }
                b(-4.69, 6.6, 2.9, 0.92, 0xb6f6ff);
                b(-3.68, 5.62, 0.92, 2.9, 0xb6f6ff);
                b(2.0, 7.0 + beat * 0.21, 1.19, 1.19, 0xffcc67);
                b(3.59, 6.04 - beat * 0.21, 1.19, 1.19, 0xff6180);
            }
            Camera => {
                b(-5.2, 4.53, 10.4, 4.65, 0x30344b);
                b(-4.42, 3.87, 2.2, 0.72, 0xc9d8f6);
                b(-5.2, 5.1, 10.4, 0.83, 0xb2c0de);
                for (size, color) in [(2.25, 0xc1cdea), (1.76, ink), (0.91, 0x75c7ef)] {
                    b(-size, 6.86 - size, size * 2.0, size * 2.0, color);
                }
                let flash = 2.35 * pose.wink;
                b(3.13 - flash, 4.75, 2.0 * flash, 0.8, 0xfffacc);
                b(2.73, 5.15 - flash, 0.8, 2.0 * flash, 0xfffacc);
            }
            _ => {}
        }
    }

    unsafe fn crab(&self, pose: &AgentPose) {
        let b = |x, y, w, h, color| self.block(x, y, w, h, color);
        for (x, side) in [(-5.0, 1.0), (-3.0, -1.0), (2.0, 1.0), (4.0, -1.0)] {
            let step = (side * pose.stride).max(0.0);
            b(x + 0.38 * step, 7.0, 1.0, 3.0 - step - pose.wave, 0xe39072);
        }
        for (x, side) in [(-8.0, -1.0), (5.5, 1.0)] {
            let raise = if side > 0.0 { pose.salute * (2.15 + 1.3 * pose.beat.sin()) } else { 0.0 };
            let y = 4.0 + 0.75 * side * pose.stride - 2.65 * pose.wave - raise;
            b(x, y, 2.5, 2.0, 0xd96d4e);
            b(x, y, 2.5, 1.6, 0xed906a);
        }
        b(-6.0, 0.0, 12.0, 8.0, 0xd67a60);
        b(-6.0, 0.0, 11.6, 7.35, 0xe58c70);
        b(-6.0, 0.0, 12.0, 0.58, 0xf5a788);
        b(-6.0, 0.5, 0.48, 6.0, 0xf5966d);
        for x in [-3.5, 3.5] {
            let blink = if x > 0.0 { pose.blink.max(pose.wink) } else { pose.blink };
            let h = 1.68 - blink * 1.03;
            let w = 1.2 + blink * 1.05;
            b(x + pose.gaze - w * 0.5, 3.1 - h * 0.5, w, h, 0x21161b);
        }
        if pose.lens > 0.0 {
            let x = self.cx + (3.5 + pose.gaze) * self.x_unit;
            let y = self.top + (3.1 + 2.1 * (1.0 - pose.lens)) * self.y_unit;
            let r = 2.62 * self.x_unit * pose.lens;
            let glass = ell(pt(x, y), r, r);
            self.brush.SetColor(&agent_color(0x243445, pose.lens));
            self.dc.DrawLine(pt(x + 0.65 * r, y + 0.65 * r), pt(x + 1.47 * r, y + 1.49 * r), self.brush, 1.28 * self.x_unit, redondo().as_ref());
            self.dc.FillEllipse(&glass, self.brush);
            self.brush.SetColor(&agent_color(0x8bdcff, pose.lens));
            self.dc.FillEllipse(&ell(pt(x, y), r * 0.74, r * 0.74), self.brush);
            self.brush.SetColor(&agent_color(0x172336, pose.lens));
            self.dc.FillEllipse(&ell(pt(x, y), r * 0.34, r * 0.45), self.brush);
            self.brush.SetColor(&agent_color(0xffffff, pose.lens));
            self.dc.FillEllipse(&ell(pt(x - 0.34 * r, y - 0.38 * r), r * 0.2, r * 0.2), self.brush);
        }
        if pose.shades > 0.0 {
            let h = pose.shades;
            let y = 1.85 * h;
            b(-6.0, y, 12.0, 0.85 * h, 0x171929);
            for x in [-5.3, 0.9] {
                b(x, y, 4.4, 2.6 * h, 0x161828);
                b(x + 0.62, y + 2.35 * h, 3.16, 0.75 * h, 0x161828);
                let shine = (pose.sweep * std::f32::consts::PI).sin().max(0.0);
                if shine > 0.0 {
                    let sx = x + 0.3 + 2.24 * pose.sweep;
                    b(sx, y + h * 1.36, shine, 0.86 * h, 0x7ac8ff);
                    b(sx + 0.71, y + h * 0.52, shine, 0.86 * h, 0xe4f6ff);
                }
            }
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
}

unsafe fn agente_mascote(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, codex: bool, cx: f32, base: f32, p: f32, g: Gesto, t: Option<f64>, fase: f64) {
    let seconds = t.map(|ms| ms * 0.001 + fase);
    let pose = agent_pose(codex, g, seconds);
    let y_unit = p * (1.0 - pose.squash);
    let top = base - 10.0 * y_unit - pose.lift * p;
    if codex {
        let size = if p >= 1.5 { 12.0 * p } else { agente_largura(true, p) };
        codex_cloud(dc, br, pt(cx, top + 5.0 * y_unit), size, &pose);
    } else {
        let sprite = AgentSprite { dc, brush: br, cx, top, x_unit: p * (1.0 + 0.55 * pose.squash), y_unit };
        let mut old = mat::ident();
        if pose.tilt != 0.0 {
            dc.GetTransform(&mut old);
            dc.SetTransform(&mat::mul(&mat::rot(pose.tilt, cx, top + 5.0 * y_unit), &old));
        }
        sprite.crab(&pose);
        sprite.prop(&pose);
        if pose.tilt != 0.0 {
            dc.SetTransform(&old);
        }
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
            let y = base - p * (if codex { 13.1 } else { 12.1 } + wave * 1.45);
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
        return pedido_ativo() || matches!(st.peek.glyph, PEEK_CLAUDE | PEEK_CODEX) && anim::now() - st.mode_at < if st.peek.glyph == PEEK_CLAUDE { 4800.0 } else { 1400.0 };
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

unsafe fn agent_burst(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, c: Ponto, burst: f32, accent: u32, variant: u64) {
    use std::f32::consts::{PI, TAU};
    let spread = 1.0 - (1.0 - burst).powi(3);
    let a = (PI * burst).sin();
    br.SetColor(&agent_color(accent, (1.0 - burst).powi(2) * 0.55));
    let radius = 12.0 + 9.0 * spread;
    dc.DrawEllipse(&ell(c, radius, radius), br, 1.1, None);
    match variant % 4 {
        1 => {
            for (i, dx) in [-18.5, -9.7, 8.7, 18.5].into_iter().enumerate() {
                let u = (burst - 0.055 * i as f32).max(0.0);
                let x = c.x + dx + 1.4 * (TAU * u + i as f32).sin();
                let y = c.y + if i == 0 || i == 3 { 9.5 - 28.0 * u } else { -5.5 - 16.0 * u };
                pixel_heart(dc, br, pt(x, y), 0.83 * a * (u * 7.0).min(1.0), a);
            }
        }
        2 => {
            for (i, color) in [0xffd05c, 0x79f4cf, 0xb7aaff].into_iter().enumerate() {
                for trail in (0..7).rev() {
                    let u = burst - trail as f32 * 0.016;
                    let (sn, cs) = (TAU * (i as f32 / 3.0 + 0.87 * u)).sin_cos();
                    let r = 13.0 + 7.0 * spread;
                    let size = 2.25 * (1.0 - trail as f32 * 0.13);
                    br.SetColor(&agent_color(color, a * (1.0 - trail as f32 * 0.12)));
                    dc.FillEllipse(&ell(pt(c.x + cs * r, c.y + sn * r), size, size), br);
                }
            }
        }
        3 => {
            for i in 0..14 {
                let theta = -PI * (0.08 + 0.84 * i as f32 / 13.0);
                let x = c.x + theta.cos() * 21.0 * spread;
                let y = c.y - 4.0 + theta.sin() * (14.0 + 2.1 * (i % 3) as f32) * spread + 20.0 * burst * burst;
                let (sn, cs) = (TAU * (1.7 * burst + i as f32 * 0.38)).sin_cos();
                br.SetColor(&agent_color([0x81dfff, 0xffda64, 0xff7994, 0xa48cff, 0x7efdc0][i % 5], a));
                dc.DrawLine(pt(x - 1.75 * cs, y - 1.75 * sn), pt(x + 1.75 * cs, y + 1.75 * sn), br, 1.75, None);
            }
        }
        _ => {
            for (i, (dx, dy)) in [(-21.0, -6.0), (-15.0, -17.0), (-6.0, -21.0), (5.0, -19.0),
                (16.0, -16.0), (21.0, -5.0), (-19.0, 6.0), (18.0, 4.0)].into_iter().enumerate() {
                let x = c.x + dx * (0.45 + 0.55 * spread);
                let y = c.y + dy * spread + 11.0 * burst * burst;
                let size = if i % 3 == 1 { 2.6 } else { 1.45 };
                br.SetColor(&agent_color([accent, 0xffdd80, 0x79f4cf, 0xf4faff][i % 4], a));
                for (w, h) in [(size, 0.62), (0.62, size)] {
                    dc.FillRectangle(&rf(x - w * a, y - h * a, x + w * a, y + h * a), br);
                }
            }
        }
    }
}

unsafe fn agente_peek_icone(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, c: Ponto, glyph: u16, elapsed: f64) {
    let codex = glyph == PEEK_CODEX;
    let time = if s().foto.is_some() { claude_tempo() } else if anim::reduce_motion() { None } else { Some(elapsed) };
    let t = time.unwrap_or(2000.0) as f32 * 0.001;
    let accent = if codex { 0x929aff } else { 0xff9b6c };
    let burst = ((t - 0.30) / 0.98).clamp(0.0, 1.0);
    if burst > 0.0 && burst < 1.0 {
        let variant = if s().foto.is_some() {
            shell::setting("agent_celebration", "0").parse().unwrap_or(0)
        } else {
            FIM_VISTO.load(Ordering::Relaxed).saturating_sub(1)
        };
        agent_burst(dc, br, c, burst, accent, variant);
    }
    let ending = match FIM_VISTO.load(Ordering::Relaxed) % 3 {
        0 => Clawd::Dance,
        1 => Clawd::Happy,
        _ => Clawd::Jump,
    };
    if codex || t < 1.4 || t > 1.4 + ending.clip().2 as f32 / 1000.0 || time.is_none()
        || !s().clawd.draw(dc, ending, ((t - 1.4) * 1000.0) as u32, c, 23.0, 21.0) {
        agente_mascote(dc, br, codex, c.x, c.y + 7.5, 1.5, Gesto::Pula, time, 0.0);
    }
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

unsafe fn agent_exchange(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, start: f32, gap: f32, cy: f32, cue: AgentCue) {
    use AgentAct::*;
    let k = cue.weight;
    if k <= 0.0 { return; }
    let mid = start + gap * 0.5;
    match cue.act {
        Rally => {
            let phase = ((cue.progress - 0.125) * 2.0).rem_euclid(1.0);
            let u = 1.0 - (2.0 * phase - 1.0).abs();
            let r = 2.3 * k;
            let x = start + r + (gap - 2.0 * r) * u;
            let y = cy + 1.4 - 24.0 * u * (1.0 - u);
            br.SetColor(&agent_color(0xffbd48, k));
            dc.FillEllipse(&ell(pt(x, y), r, r), br);
            br.SetColor(&agent_color(0xffefad, k));
            dc.FillEllipse(&ell(pt(x - 0.31 * r, y - 0.29 * r), r * 0.4, r * 0.4), br);
        }
        Heart => {
            let beat = cue.phase(4.0).cos();
            pixel_heart(dc, br, pt(mid, cy - 0.72 * beat), k * (1.0 + 0.18 * beat), k);
        }
        Duet => {
            for i in -2..=2 {
                let x = mid + 2.15 * i as f32;
                let h = (1.1 + 3.5 * (cue.phase(3.0) + i as f32 * 0.68).sin().abs()) * k;
                br.SetColor(&agent_color(if i < 0 { 0xffab82 } else if i == 0 { 0xffebc5 } else { 0xa7a4ff }, k));
                dc.FillRectangle(&rf(x - 0.73, cy - h, x + 0.73, cy + h), br);
            }
        }
        Finale => {
            let theta = cue.phase(3.0);
            let radius = (1.0 - theta.cos()) * k * 2.95;
            for i in 0..8 {
                let (sn, cs) = (i as f32 * std::f32::consts::FRAC_PI_4 + theta * 0.25).sin_cos();
                let c = pt(mid + cs * radius, cy + sn * radius);
                br.SetColor(&agent_color([0xff8d72, 0x88f6e5, 0xffdb62, 0xa295ff][i % 4], k));
                dc.FillEllipse(&ell(c, 1.04 * k, 1.04 * k), br);
            }
        }
        _ => {}
    }
}

unsafe fn agentes_fechada(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, wing_l: f32, wing_r: f32, cy: f32, closed_h: f32) {
    let f = fonts();
    let vivas = agentes_vivos();
    let t = claude_tempo();
    let p = (closed_h * 0.064).clamp(1.0, 1.48);
    let mut x = wing_l + 7.0;
    let tipos: Vec<&Viva> = [false, true].into_iter().filter_map(|codex| {
        vivas.iter().filter(|v| v.codex == codex).max_by_key(|v| activity_priority(v))
    }).collect();
    if tipos.is_empty() {
        draw_claude_fechada(dc, br, wing_l, wing_r, cy, closed_h);
        return;
    }
    let travel = s().stage.travel;
    let paired = tipos.len() == 2 && vivas.len() == 2 && travel == 0.0 && tipos.iter().all(|v| v.activity == Activity::Working);
    let cue = t.filter(|_| paired).map(|ms| AgentCue::at(ms / 1000.0, true)).unwrap_or_default();
    let exchange = matches!(cue.act, AgentAct::Rally | AgentAct::Heart | AgentAct::Duet | AgentAct::Finale);
    let gap = match cue.act {
        AgentAct::Rally => 4.0 + 14.0 * agent_ease(cue.progress / 0.14),
        AgentAct::Finale => 4.0 + 14.0 * agent_ease((1.0 - cue.progress) / 0.14),
        AgentAct::Heart | AgentAct::Duet => 18.0,
        _ => 4.0,
    };
    for (index, v) in tipos.iter().enumerate() {
        let w = agente_largura(v.codex, p);
        let gesture = if paired { Gesto::Paired(index == 1) } else { Gesto::Trabalha };
        let cx = x + w / 2.0;
        if travel < 0.96 {
            let unit = p * (1.0 - travel);
            session_mascot(dc, br, v, cx, cy + 5.0 * unit, unit, t, gesture);
        }
        let mark = v.activity != Activity::Working && (vivas.len() <= 2 || matches!(v.activity, Activity::Asking | Activity::Approval));
        if travel > 0.0 {
            activity_mark(dc, br, pt(cx, cy), v.activity, activity_clock(v, t), travel * 1.45, v.codex);
        } else if mark {
            activity_mark(dc, br, pt(x + w + 5.2, cy), v.activity, activity_clock(v, t), 1.06, v.codex);
        }
        if mark { x += 9.5; }
        if exchange && index == 0 {
            agent_exchange(dc, br, x + w, gap, cy, cue);
        }
        x += w + gap;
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
        session_mascot(dc, br, v, row.left + 17.0, row.top + 25.5, p, t, Gesto::Trabalha);
        let titulo = if v.nome.is_empty() { v.projeto.clone() } else { v.nome.clone() };
        text(dc, br, &titulo, &f.sub, rf(row.left + 36.0, row.top + 3.0, row.right - 56.0, row.top + 19.0), WHITE);
        let quem = if v.codex { "Codex" } else { "Claude" };
        let status = activity_label(v.activity);
        let sub = if v.projeto.is_empty() || v.projeto == titulo { format!("{quem} · {status}") } else { format!("{quem} · {status} · {}", v.projeto) };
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
    fn cloud_clears_the_closed_pill_border() {
        let unit = 22.0 * 0.064;
        let radius = super::agente_largura(true, unit) * 8.12 / 16.0;
        for frame in 0..=4800 {
            let pose = agent_pose(true, Gesto::Trabalha, Some(frame as f64 / 100.0));
            assert!(pose.lift.abs() * unit + radius < 9.0);
        }
    }

    #[test]
    fn work_scenes_repeat_without_overlapping_props() {
        let mut seen = [false; 8];
        for frame in 0..4800 {
            let t = frame as f64 / 100.0;
            let crab = agent_pose(false, Gesto::Trabalha, Some(t));
            let cloud = agent_pose(true, Gesto::Trabalha, Some(t));
            assert!(crab.lens + crab.typing + crab.salute + crab.shades <= 1.0);
            assert!(cloud.smile + cloud.thinking + cloud.scan + cloud.orbit <= 1.0);
            let activities = [crab.lens, crab.typing, crab.salute, crab.shades, cloud.smile, cloud.thinking, cloud.scan, cloud.orbit];
            for (present, weight) in seen.iter_mut().zip(activities) {
                *present |= weight > 0.99;
            }
            let next = agent_pose(true, Gesto::Trabalha, Some(t + super::AGENT_LOOP));
            assert!((cloud.tilt - next.tilt).abs() < 0.001);
        }
        assert!(seen.into_iter().all(|v| v));
    }

    #[test]
    fn duo_uses_one_clock_and_solo_never_waits_for_a_partner() {
        use super::{AgentAct, AgentCue};
        let mut seen = std::collections::HashSet::new();
        for frame in 0..4800 {
            let t = frame as f64 / 100.0;
            let solo = AgentCue::at(t, false);
            assert!(!matches!(solo.act, AgentAct::Rally | AgentAct::Duet | AgentAct::Heart | AgentAct::Finale));
            let left = agent_pose(false, Gesto::Paired(false), Some(t));
            let right = agent_pose(true, Gesto::Paired(true), Some(t));
            assert_eq!(left.cue.act, right.cue.act);
            assert_eq!(left.cue.progress, right.cue.progress);
            assert!((0.0..=1.0).contains(&left.cue.weight));
            if left.cue.weight > 0.99 || left.cue.act == AgentAct::Classic {
                seen.insert(left.cue.act as u8);
            }
            assert!(right.lift.abs() * 1.408 + 7.69 < 9.0);
            assert!(left.lift - 10.0 * left.squash < 1.39);
        }
        assert_eq!(seen.len(), 13);
    }

    #[test]
    fn static_frame_keeps_faces_open_and_feet_grounded() {
        for codex in [false, true] {
            for mode in [Gesto::Trabalha, Gesto::Paired(false), Gesto::Paired(true), Gesto::Espia, Gesto::Pula] {
                let pose = agent_pose(codex, mode, None);
                assert_eq!(pose.cue.weight, 0.0);
                assert_eq!(pose.lens + pose.typing + pose.salute + pose.shades + pose.smile + pose.thinking + pose.scan + pose.orbit + pose.tilt.abs(), 0.0);
                assert_eq!((pose.lift, pose.stride, pose.blink, pose.squash), (0.0, 0.0, 0.0, 0.0));
            }
        }
    }
}
