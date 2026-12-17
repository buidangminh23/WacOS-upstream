#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hero {
    DoctorDoom,
    IronMan,
    Captain,
    Thor,
    Hulk,
    SpiderMan,
    Strange,
    Thanos,
    Panther,
    Wanda,
    Vision,
    BlackWidow,
    WarMachine,
    Falcon,
    Bucky,
    Shuri,
    Okoye,
    Wong,
    Nebula,
    StarLord,
    Gamora,
    Rocket,
    Groot,
    Drax,
    Mantis,
}

const HEROES: [Hero; 25] = [
    Hero::DoctorDoom,
    Hero::IronMan,
    Hero::Captain,
    Hero::Thor,
    Hero::Hulk,
    Hero::SpiderMan,
    Hero::Strange,
    Hero::Thanos,
    Hero::Panther,
    Hero::Wanda,
    Hero::Vision,
    Hero::BlackWidow,
    Hero::WarMachine,
    Hero::Falcon,
    Hero::Bucky,
    Hero::Shuri,
    Hero::Okoye,
    Hero::Wong,
    Hero::Nebula,
    Hero::StarLord,
    Hero::Gamora,
    Hero::Rocket,
    Hero::Groot,
    Hero::Drax,
    Hero::Mantis,
];

impl Hero {
    fn style(self) -> (&'static str, Suit, u32, u32, u32) {
        match self {
            Self::DoctorDoom => ("Doctor Doom", Suit::Rift, 0x09241e, 0x206745, 0x7effaa),
            Self::IronMan => ("Iron Man", Suit::Jet, 0x6b0c16, 0xdd2921, 0x93faff),
            Self::Captain => ("Captain America", Suit::Prism, 0x0e2443, 0x2661a5, 0xeaf6ff),
            Self::Thor => ("Thor", Suit::Storm, 0x172135, 0xb02c39, 0x9de7ff),
            Self::Hulk => ("Hulk", Suit::Titan, 0x193f27, 0x56b740, 0xc1ff74),
            Self::SpiderMan => ("Spider-Man", Suit::Comet, 0x122755, 0xda2335, 0xffffff),
            Self::Strange => ("Doctor Strange", Suit::Rift, 0x142651, 0xb82823, 0xffbd4d),
            Self::Thanos => ("Thanos", Suit::Titan, 0x392051, 0x8254ad, 0xffca54),
            Self::Panther => ("Black Panther", Suit::Ranger, 0x0e1020, 0x433473, 0xc9aeff),
            Self::Wanda => ("Scarlet Witch", Suit::Comet, 0x510924, 0xbf1f4b, 0xff5b8e),
            Self::Vision => ("Vision", Suit::Comet, 0x174c50, 0x961d55, 0xfff183),
            Self::BlackWidow => ("Black Widow", Suit::Ranger, 0x152134, 0x385162, 0x79e6ff),
            Self::WarMachine => ("War Machine", Suit::Jet, 0x141d2c, 0x626f83, 0xff6045),
            Self::Falcon => ("Falcon", Suit::Jet, 0x202536, 0xae2634, 0xf8fbff),
            Self::Bucky => ("Winter Soldier", Suit::Ranger, 0x1a2933, 0x506475, 0xfc4848),
            Self::Shuri => ("Shuri", Suit::Drone, 0x2a1645, 0x7636bd, 0x72f6ff),
            Self::Okoye => ("Okoye", Suit::Ranger, 0x600f1d, 0xde4528, 0xffdc79),
            Self::Wong => ("Wong", Suit::Rift, 0x3f1f43, 0x945074, 0xffb74e),
            Self::Nebula => ("Nebula", Suit::Ranger, 0x291d53, 0x6344a3, 0x7cdeff),
            Self::StarLord => ("Star-Lord", Suit::Ranger, 0x43132b, 0xa6303a, 0xff4f46),
            Self::Gamora => ("Gamora", Suit::Ranger, 0x172f27, 0x2ea767, 0xc6ff8b),
            Self::Rocket => ("Rocket", Suit::Drone, 0x382231, 0xcb642e, 0xffcb64),
            Self::Groot => ("Groot", Suit::Titan, 0x43270f, 0x996038, 0xa4ef4e),
            Self::Drax => ("Drax", Suit::Titan, 0x224045, 0x638885, 0xfa5f4d),
            Self::Mantis => ("Mantis", Suit::Drone, 0x153529, 0x308b6b, 0xffffa4),
        }
    }

    fn colors(self) -> (u32, u32, u32) {
        let (_, _, dark, mid, light) = self.style();
        (dark, mid, light)
    }

    fn name(self) -> &'static str {
        self.style().0
    }
}

include!("ilha_cosmic.rs");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suit {
    Jet,
    Prism,
    Comet,
    Titan,
    Storm,
    Ranger,
    Rift,
    Drone,
}

impl Suit {
    fn motion(self, w: f32, side: f32, u: f32) -> (f32, f32, f32) {
        use std::f32::consts::TAU;
        let a = u * TAU;
        let lane = side * (w * 0.275).max(26.0);
        let reach = if side == 0.0 { w * 0.4 } else { lane.abs() - 21.5 };
        let (x, y, roll) = match self {
            Self::Jet => {
                let lift = agent_ease((u - 0.10) / 0.15) * agent_ease((0.92 - u) / 0.13);
                let dash = 2.0 * (agent_ease((u - 0.24) / 0.18) - agent_ease((u - 0.58) / 0.18)) - 1.0;
                let turn = (agent_ease((u - 0.21) / 0.08) - agent_ease((u - 0.38) / 0.08))
                    - (agent_ease((u - 0.55) / 0.08) - agent_ease((u - 0.72) / 0.08));
                (reach * dash * lift, 30.5 - 8.5 * lift + 2.6 * (a * 4.0).sin(), 22.0 * turn + 3.0 * (a * 2.0).sin())
            }
            Self::Prism => {
                let strike = ((u * 3.0).fract() - 0.5).max(0.0);
                let recoil = (strike * 24.0).sin() * (-strike * 10.0).exp();
                (reach * 0.35 * a.sin(), 25.0 + 2.8 * (a * 2.0).cos() + 4.0 * recoil, -6.0 * a.sin() + 9.0 * recoil)
            }
            Self::Storm => {
                let rise = agent_ease((u - 0.12) / 0.23) - agent_ease((u - 0.48) / 0.12);
                (a.sin() * 3.0, 30.0 - rise * 11.0 + 1.4 * (a * 4.0).sin(), 8.0 * (a * 2.0).sin())
            }
            Self::Titan => {
                let hop = (u * 2.0).fract();
                let lift = ((hop - 0.12) / 0.58).clamp(0.0, 1.0);
                let arc = lift * (1.0 - lift) * 4.0;
                (4.0 * a.cos(), 32.0 - 14.0 * arc, 10.0 * (a * 2.0).cos() * arc)
            }
            Self::Ranger => {
                let dash = 2.0 * agent_ease((u - 0.23) / 0.15) - 2.0 * agent_ease((u - 0.65) / 0.15) - 1.0;
                (reach * 0.38 * dash, 26.0 + 3.0 * (a * 4.0).sin(), 9.0 * (a * 3.0).cos())
            }
            Self::Drone => (reach * 0.3 * (a * 2.0).sin(), 24.0 + 4.0 * (a * 3.0).cos(), 7.0 * (a * 2.0).cos()),
            Self::Rift => (a.sin() * 4.0, 26.0 + 2.25 * (a * 2.0).sin(), -5.0 * a.sin()),
            Self::Comet => {
                let t = agent_ease((u - 0.08) / 0.84);
                let orbit = TAU * t;
                let dir = if side > 0.0 { -1.0 } else { 1.0 };
                (
                    dir * reach * 0.84 * orbit.sin(),
                    24.5 + 4.5 * (orbit * 2.0).cos(),
                    dir * (orbit.cos() * 18.0 + 360.0 * agent_ease((t - 0.4) / 0.2)),
                )
            }
        };
        (w * 0.5 + lane + x, y, roll)
    }
}

unsafe fn suit_mascot(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    center: Ponto,
    unit: f32,
    codex: bool,
    hero: Hero,
    phase: f32,
    wide: bool,
) {
    if unit < 0.025 {
        return;
    }
    let (dark, mid, light) = hero.colors();
    let suit = hero.style().1;
    let scale = if codex { 0.86 } else { 1.0 };
    let unit = unit * scale;
    let p = |x: f32, y: f32| pt(center.x + unit * x, center.y + unit * y);
    let style = redondo();
    let line = |x, y, xx, yy, d: f32, rgb| {
        br.SetColor(&agent_color(rgb, 1.0));
        rt.DrawLine(p(x, y), p(xx, yy), br, d * unit, style.as_ref());
    };
    let block = |x: f32, y: f32, w: f32, h: f32, rgb| {
        let a = p(x, y);
        let b = p(x + w, y + h);
        br.SetColor(&agent_color(rgb, 1.0));
        rt.FillRectangle(&rf(a.x, a.y, b.x, b.y), br);
    };
    let jewel = |x, y, r: f32, rgb| {
        br.SetColor(&agent_color(rgb, 1.0));
        rt.FillEllipse(&ell(p(x, y), unit * r, unit * r), br);
    };
    let pulse = (phase * 5.0).sin();
    let brow = if codex { -5.0 } else { -4.4 };
    let collar = if codex { 5.2 } else { 1.8 };
    let plate = |points: &[(f32, f32)], rgb| {
        let mut mapped = [center; 16];
        for (dest, &(x, y)) in mapped.iter_mut().zip(points) {
            *dest = p(x, y);
        }
        br.SetColor(&agent_color(rgb, 1.0));
        poligono(rt, br, &mapped[..points.len()]);
    };
    let glow = |x, y, radius: f32, rgb| {
        for (d, opacity) in [(1.0, 0.06), (0.78, 0.12), (0.5, 0.2)] {
            br.SetColor(&agent_color(rgb, opacity));
            rt.FillEllipse(&ell(p(x, y), radius * unit * d, radius * unit * d), br);
        }
    };
    let metal = match hero {
        Hero::IronMan | Hero::Thanos | Hero::DoctorDoom | Hero::Wanda | Hero::Strange | Hero::Wong | Hero::Okoye => 0xffcc65,
        _ => 0xd5e1ff,
    };
    if wide && matches!(suit, Suit::Comet | Suit::Rift | Suit::Storm) && hero != Hero::SpiderMan {
        let billow = |t: f32, s: f32| {
            let ripple = (phase * 4.0 - t * 6.5 + s * 1.8).sin();
            let spread = 4.5 + 4.9 * t;
            let drift = -5.0 * (phase * 1.8 + t * 0.95).cos() * t;
            let drop = (if codex { 3.0 } else { 1.0 }) + 9.7 * t;
            (s * spread + drift + ripple * t * 1.45, drop + t * (ripple * 1.25 - s.abs() * 1.7))
        };
        for (l, r, color) in [(-1.0, 1.0, dark), (-0.92, -0.28, mid), (0.24, 0.93, mid), (-0.85, -0.72, light), (0.72, 0.85, light)] {
            let mut cloth = [(0.0, 0.0); 16];
            for i in 0..8 {
                let f = i as f32 / 7.0;
                cloth[i] = billow(f, l);
                cloth[15 - i] = billow(f, r);
            }
            plate(&cloth, color);
        }
    }
    if wide && suit == Suit::Jet {
        let unfold = agent_ease(phase / 1.04) * agent_ease((std::f32::consts::TAU - phase) / 0.96);
        for s in [-1.0, 1.0] {
            let span = 8.0 + unfold * 6.0;
            for i in (0..3).rev() {
                let f = i as f32;
                let y = -1.7 + f * 2.15;
                let ty = -7.1 * unfold + f * 4.0 + (phase * 4.0 + s).sin() * 0.8;
                let tx = s * (span - 0.85 * f);
                plate(&[(s * 4.0, y), (tx, ty), (tx - s * 1.6, ty + 3.25), (s * 7.0, y + 2.8), (s * 4.0, y + 2.1)], dark);
                plate(&[(s * 5.2, y + 0.1), (tx, ty), (tx - s * 1.8, ty + 1.65), (s * 6.2, y + 1.55)], if i == 0 { metal } else { mid });
                line(tx - s * 1.7, ty + 1.9, s * 8.1, y + 1.9, 0.68, light);
            }
            let x = s * 6.45;
            let flame = 10.3 + 1.6 * (phase * 17.0 + s).sin();
            glow(x, 6.6, 4.8, light);
            plate(&[(x - 1.7, 3.0), (x + 1.7, 3.0), (x + 0.7, 7.4), (x, flame + 1.0), (x - 0.9, 7.2)], mid);
            plate(&[(x - 1.2, 3.2), (x + 1.2, 3.2), (x, flame)], light);
            line(x, 3.7, x, 6.25, 1.1, 0xffffff);
        }
    }
    if codex {
        codex_cloud(rt, br, center, 16.0 * unit, &AgentPose { gaze: 0.42 * (phase * 2.0).sin(), ..Default::default() });
    } else {
        let sprite = AgentSprite { dc: rt, brush: br, cx: center.x, top: center.y - 5.0 * unit, x_unit: unit, y_unit: unit };
        sprite.crab(&AgentPose { stride: pulse * 0.65, blink: agent_ease((0.055 - (phase - 2.5).abs()) / 0.05), ..Default::default() });
    }
    let crest = if codex { -6.35 } else { -5.25 };
    let visor = if codex { -3.55 } else { -2.85 };
    let shoulder_y = if codex { 1.9 } else { 0.55 };
    if suit == Suit::Jet {
        let t = if wide { agent_ease((phase - 0.4) / 0.66) * agent_ease((5.95 - phase) / 0.55) } else { 1.0 };
        let top = crest - 1.9 + t * 0.75;
        let edge = 6.1;
        plate(
            &[(-edge, visor + 0.9), (-edge, top + 2.35), (-3.5, top), (3.5, top), (edge, top + 2.35), (edge, visor + 0.9), (0.0, visor - 0.14)],
            dark,
        );
        plate(&[(-3.5, top), (3.5, top), (1.35, visor - 0.42), (-1.35, visor - 0.42)], mid);
        line(-1.55, top + 0.28, 1.55, top + 0.28, 0.6, light);
        for s in [-1.0, 1.0] {
            let x = s * edge;
            plate(&[(s * 3.5, top), (x, top + 2.35), (x, visor + 0.2), (s * 1.25, visor - 0.72)], metal);
            if !codex && wide {
                let y = -1.76 - (1.0 - t) * 1.9;
                plate(&[(s * 0.65, y - 1.35), (s * 5.55, y - 1.72), (s * 5.0, y + 0.95), (s * 2.1, y + 0.67)], dark);
                line(s * 2.1, y, s * 4.5, y - 0.28, 0.91, light);
            }
        }
    }
    for s in [-1.0, 1.0] {
        let arm = if codex { 7.1 } else { 6.35 };
        let y = shoulder_y;
        let is_robe = matches!(suit, Suit::Comet | Suit::Rift | Suit::Storm);
        if is_robe {
            plate(&[(s * 4.0, y + 0.7), (s * 8.8, y - 4.4), (s * 7.05, y + 2.9), (s * 4.3, y + 3.4)], dark);
            plate(&[(s * 4.7, y + 0.6), (s * 8.6, y - 4.15), (s * 6.7, y + 1.45)], mid);
            line(s * 5.7, y - 0.35, s * 8.6, y - 4.15, 0.52, metal);
        } else {
            let gauntlet = if suit == Suit::Titan { 1.36 } else { 0.0 };
            let tip = (arm + 1.82 + gauntlet) * s;
            plate(
                &[
                    (s * (arm - 1.7), y - 1.3),
                    (s * arm, y - 2.85 - gauntlet),
                    (tip, y - 1.6 - gauntlet),
                    (tip, y + 2.45 + gauntlet),
                    (s * (arm - 1.2), y + 2.9 + gauntlet),
                ],
                dark,
            );
            plate(
                &[
                    (s * (arm - 1.7), y - 1.25),
                    (s * arm, y - 2.85 - gauntlet),
                    (tip, y - 1.6 - gauntlet),
                    (tip, y + 0.4),
                    (s * (arm - 1.4), y + 0.1),
                ],
                mid,
            );
            line(s * arm, y - 2.5 - gauntlet, tip, y - 1.6 - gauntlet, 0.73, metal);
            line(s * arm, y + 1.15, tip - s * 0.6, y + 1.15, 0.8, light);
            if suit == Suit::Titan {
                for n in 0..3 {
                    block(s * (arm + 0.82) - 1.05, y - 2.7 + n as f32 * 1.08, 2.1, 0.47, dark);
                }
            }
        }
        let width = if codex { 5.9 } else { 5.35 };
        let shoulder = if codex { collar - 1.6 } else { collar - 0.86 };
        let low = collar + 2.42;
        plate(&[(width * s, shoulder - 0.6), (0.0, collar + 0.12), (0.0, low), (width * s, collar + 1.3)], dark);
        line(width * s, shoulder, 0.0, collar + 0.86, 1.05, mid);
        match suit {
            Suit::Jet => {
                line(5.5 * s, visor, 5.1 * s, shoulder, 1.05, dark);
                line(4.65 * s, shoulder + 0.75, 2.35 * s, collar + 0.8, 0.7, metal);
            }
            Suit::Prism | Suit::Storm => {
                let spread = if suit == Suit::Storm { 8.5 } else { 5.8 };
                plate(&[(5.7 * s, brow + 2.0), (s * spread, brow - 2.5), (s * 3.0, brow - 0.4), (0.0, brow - 2.64), (0.0, brow + 0.98)], dark);
                plate(&[(s * spread, brow - 2.5), (s * 3.0, brow - 0.4), (0.0, brow - 2.64), (0.0, brow - 0.55), (s * 3.1, brow + 0.6)], metal);
                line(5.2 * s, brow + 0.9, 4.6 * s, brow + 2.3, 1.2, mid);
                if suit == Suit::Storm {
                    line(5.7 * s, brow + 0.4, 8.7 * s, brow - 0.7, 0.94, light);
                }
            }
            Suit::Comet | Suit::Rift => {
                let height = if suit == Suit::Rift { 3.25 } else { 2.05 };
                plate(&[(s * 6.0, brow + 2.16), (s * 5.6, brow - 0.95), (0.0, brow - height), (0.0, brow - 0.1)], dark);
                plate(&[(s * 5.2, brow - 0.85), (0.0, brow - height), (0.0, brow - 0.58)], mid);
                line(s * 5.7, brow + 1.75, s * 3.6, brow - 0.2, 0.68, light);
                line(s * 5.7, shoulder, 0.0, collar + 0.25, 1.85, mid);
            }
            Suit::Titan => {
                plate(&[(0.0, brow - 1.3), (s * 4.0, brow - 1.5), (s * 5.6, brow + 1.6), (0.0, brow + 1.1)], dark);
                line(0.0, brow - 0.5, s * 4.4, brow - 0.75, 1.3, mid);
                line(s * 1.7, brow + 1.25, s * 4.3, brow + 0.94, 0.64, light);
            }
            Suit::Drone => {
                let tip = 7.6 + pulse * 0.65;
                line(s * 3.4, brow + 0.35, s * tip, brow - 3.5, 0.85, dark);
                jewel(s * tip, brow - 3.5, 1.15, light);
                line(s * 4.5, brow - 0.1, 0.0, brow + 0.67, 1.9, dark);
                line(s * 4.4, brow - 0.26, 0.0, brow + 0.52, 0.7, mid);
            }
            Suit::Ranger => {
                line(s * 5.6, brow + 0.45, 0.0, brow + 0.08, 2.2, dark);
                line(s * 5.5, brow + 0.48, 0.0, brow + 0.25, 0.88, light);
                if s > 0.0 {
                    let y = if codex { 1.7 } else { -1.85 };
                    br.SetColor(&agent_color(light, 1.0));
                    rt.DrawEllipse(&ell(p(3.3, y), unit * 1.97, unit * 1.97), br, unit * 0.74, None);
                }
            }
        }
    }
    if matches!(suit, Suit::Prism | Suit::Storm | Suit::Rift) {
        let y = brow - 1.1;
        plate(&[(0.0, y - 1.65), (1.42, y), (0.0, y + 1.75), (-1.42, y)], mid);
        jewel(0.0, y, 0.76, light);
    }
    let core = collar + 1.0;
    if wide {
        glow(0.0, core, 4.45 + pulse, light);
    }
    plate(&[(0.0, core - 1.92), (2.1, core), (0.0, core + 1.9), (-2.1, core)], dark);
    plate(&[(0.0, core - 1.2), (1.38, core), (0.0, core + 1.2), (-1.38, core)], light);
    jewel(0.0, core, 0.61 + 0.14 * pulse, 0xffffff);
    use Hero::*;
    let raised = 0.5 - 0.5 * (phase * 2.0).cos();
    let mask = |rgb| {
        if codex {
            jewel(0.0, -0.4, 6.35, rgb);
        } else {
            block(-5.45, -4.18, 10.9, 5.8, rgb);
        }
    };
    let eyes = |rgb| {
        if codex {
            line(-3.55, -2.04, -1.5, 0.0, 1.3, rgb);
            line(-3.55, 2.04, -1.5, 0.0, 1.3, rgb);
            line(0.25, 1.95, 3.35, 1.95, 1.28, rgb);
        } else {
            for s in [-1.0, 1.0] {
                block(s * 3.15 - 0.68, -2.92, 1.36, 2.12, rgb);
            }
        }
    };
    match hero {
        DoctorDoom => {
            let steel = 0xafbdbf;
            let top = if codex { -9.2 } else { -7.7 };
            let jaw = if codex { 4.68 } else { 2.7 };
            let b = if codex { -2.65 } else { -3.4 };
            let mask_width = if codex { 5.25 } else { 4.84 };
            for s in [-1.0, 1.0] {
                let edge = s * mask_width;
                plate(
                    &[(0.0, top), (s * 3.7, top + 0.65), (s * 6.8, top + 3.12), (s * 8.5, jaw - 0.66), (s * 6.1, jaw + 0.85), (0.0, jaw)],
                    dark,
                );
                plate(&[(0.0, top), (s * 3.7, top + 0.65), (s * 6.8, top + 3.12), (s * 7.7, jaw - 0.85), (edge, b + 0.4), (0.0, b - 1.54)], mid);
                line(0.0, top + 0.24, s * 3.5, top + 0.88, 0.47, 0x65b579);
                plate(&[(0.0, b - 1.37), (edge, b + 0.24), (edge * 0.95, jaw - 1.6), (s * 2.6, jaw), (0.0, jaw)], 0x19212a);
                plate(&[(0.0, b - 1.05), (edge * 0.94, b + 0.47), (s * 1.35, b + 1.57)], if s > 0.0 { 0x89959b } else { 0xdfedef });
                plate(
                    &[(edge * 0.88, b + 1.85), (edge * 0.85, jaw - 1.86), (s * 2.1, jaw - 0.67), (s * 1.0, b + 2.71)],
                    if s > 0.0 { 0x65747b } else { steel },
                );
                line(s * 3.4, jaw - 1.42, s * 1.9, jaw - 0.7, 0.4, 0xecf2ff);
                jewel(s * 4.7, jaw + 0.46, 1.3, 0x654927);
                jewel(s * 4.7, jaw + 0.46, 0.91, 0xf7ce70);
                line(s * 3.7, jaw + 0.73, 0.0, jaw + 1.54, 0.49, 0xffd786);
            }
            if codex {
                eyes(0x92ffbb);
            } else {
                for s in [-1.0, 1.0] {
                    line(s * 3.82, b + 1.05, s * 1.65, b + 1.63, 0.7, 0x98ffc6);
                }
                plate(&[(-0.42, b + 0.4), (-1.0, 0.0), (0.88, -0.1), (0.0, b + 0.34)], 0xf8fafb);
                plate(&[(-0.25, b + 0.1), (-1.14, 0.03), (0.0, 0.19), (0.85, -0.11)], 0xb6c9d0);
                line(-1.5, 0.93, 1.5, 0.93, 0.46, 0x879699);
                line(-1.65, 1.72, 1.65, 1.72, 0.55, 0x778791);
            }
            if wide {
                for i in -2..=2 {
                    jewel(i as f32 * 1.33, jaw + 1.54 - (i as f32).abs() * 0.21, 0.33, 0xffe49c);
                }
                let hand = 2.7 - 6.7 * raised;
                line(6.4, 2.55, 10.5, hand, 3.7, 0x283a3c);
                line(7.4, 2.1, 10.5, hand, 1.76, steel);
                jewel(10.5, hand, 2.36, 0x1c2c30);
                line(10.15, hand, 10.52, hand - 4.0, 1.5, 0x5b7176);
                glow(10.52, hand - 4.16, 4.7 * raised, light);
                jewel(10.52, hand - 4.16, 1.26 * raised, light);
            }
        }
        IronMan | WarMachine => {
            let face = if hero == IronMan { 0xffc859 } else { 0xaab4c6 };
            let bottom = if codex { 4.1 } else { 1.56 };
            for s in [-1.0, 1.0] {
                plate(
                    &[(0.0, visor), (s * 2.8, crest + 0.16), (s * 5.32, visor), (s * 5.05, bottom - 2.11), (s * 3.0, bottom), (0.0, bottom)],
                    face,
                );
                plate(
                    &[(s * 5.19, visor + 0.35), (s * 4.78, bottom - 1.84), (s * 2.5, bottom), (s * 3.0, bottom - 1.8)],
                    if hero == IronMan { 0xe38a23 } else { 0x515f79 },
                );
                if !codex {
                    line(s * 1.58, -1.5, s * 4.16, -2.03, 1.56, dark);
                    line(s * 1.58, -1.5, s * 4.16, -2.03, 0.85, light);
                }
            }
            if codex {
                eyes(0x142942);
            }
            plate(&[(-1.6, core - 0.84), (1.6, core - 0.84), (0.0, core + 1.54)], 0xcafaff);
            if hero == WarMachine && wide {
                line(6.24, -0.44, 8.26, -7.0, 3.5, dark);
                line(8.26, -7.0, 12.2, -7.6, 2.8, mid);
                jewel(12.12, -7.6, 1.03, light);
                glow(12.12, -7.6, 3.2 * raised, light);
            }
        }
        Captain => {
            plate(
                &[(-5.4, brow + 1.6), (-5.0, brow - 0.59), (-2.7, brow - 1.85), (2.7, brow - 1.85), (5.2, brow - 0.65), (5.4, brow + 1.6)],
                mid,
            );
            for s in [-1.0, 1.0] {
                line(0.0, brow - 1.52, s * 1.09, brow + 0.72, 0.68, light);
            }
            line(-0.7, brow + 0.15, 0.7, brow + 0.15, 0.41, light);
            if wide {
                let x = -7.9 - 1.05 * raised;
                let y = 2.95 - 1.55 * raised;
                for (r, c) in [(5.42, 0x75132c), (5.04, 0xe73044), (4.04, 0xffffff), (3.1, 0xd7233d), (2.35, 0x1a50a8)] {
                    jewel(x, y, r, c);
                }
                let mut star = [(x, y); 10];
                for (i, point) in star.iter_mut().enumerate() {
                    let a = phase * 2.0 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { 2.15 } else { 0.95 };
                    *point = (x + r * a.sin(), y - r * a.cos());
                }
                plate(&star, 0xffffff);
            }
        }
        SpiderMan | Panther => {
            let spider = hero == SpiderMan;
            mask(if spider { 0xe32838 } else { 0x191a2e });
            for s in [-1.0, 1.0] {
                if spider {
                    for i in 0..3 {
                        let dy = i as f32 * 2.85;
                        line(0.0, -1.0, s * 5.0, -4.8 + dy, 0.38, dark);
                    }
                    line(0.0, -4.1, 0.0, 1.5, 0.44, dark);
                } else {
                    plate(&[(s * 6.0, -2.35), (s * 6.08, -7.1), (s * 2.46, -4.5)], dark);
                    line(s * 5.57, -6.04, s * 4.3, -4.5, 0.76, light);
                    for i in 1..=3 {
                        let x = s * i as f32 * 1.6;
                        plate(&[(x - 0.62, collar + 0.44), (x + 0.62, collar + 0.44), (x, collar + 1.98)], light);
                    }
                }
                if !codex {
                    plate(&[(s * 5.1, -3.9), (s * 0.55, -1.6), (s * 2.04, 0.2), (s * 4.58, -0.58)], 0x090d1e);
                    plate(&[(s * 4.25, -3.0), (s * 1.5, -1.45), (s * 2.3, -0.52), (s * 3.91, -1.0)], light);
                }
            }
            if codex {
                eyes(0xffffff);
            }
        }
        Thor if wide => {
            let y = 3.82 - 7.7 * raised;
            line(-6.46, 3.1, -10.5, y - 1.0, 1.95, 0x83432f);
            line(-9.85, y + 2.55, -10.52, y - 3.71, 1.6, 0xa5683c);
            plate(&[(-10.1, y - 2.7), (-13.03, y - 4.28), (-13.24, y + 0.53), (-10.1, y - 0.18), (-7.4, y - 0.6), (-7.4, y - 2.85)], 0xb5c7d3);
            line(-13.08, y - 3.23, -13.12, y + 0.35, 0.84, light);
            glow(-11.13, y - 2.3, 4.1 * raised, light);
        }
        Hulk | Thanos => {
            mask(if hero == Hulk { 0x7bc543 } else { 0xab77ce });
            if hero == Hulk {
                for i in -2..=2 {
                    block(i as f32 * 2.1 - 1.15, brow - 1.6, 2.4, 2.37 + (i as f32 * 2.8).cos() * 0.6, 0x153127);
                }
            } else {
                for i in -2..=2 {
                    block(i as f32 * 0.99 - 0.2, if codex { 3.1 } else { 0.35 }, 0.44, 1.23, 0x683979);
                }
            }
            eyes(0x162016);
            if wide {
                let flex = agent_ease((raised - 0.12) / 0.78);
                power_fist(rt, br, p(-9.68 + 0.45 * flex, 1.24 - 2.58 * flex), unit * 0.87, phase, hero == Thanos);
            }
        }
        Wanda => {
            for s in [-1.0, 1.0] {
                plate(
                    &[
                        (0.0, brow + 1.6),
                        (s * 3.12, brow - 2.05),
                        (s * 5.6, brow + 0.4),
                        (s * 6.9, brow - 3.05),
                        (s * 6.0, brow + 3.6),
                        (s * 3.29, brow - 0.27),
                    ],
                    0xe5294c,
                );
                if wide {
                    glow(s * 9.0, 1.2, 5.3, light);
                    jewel(s * 9.0, 1.2, 1.28 + raised, light);
                }
            }
        }
        Vision => {
            mask(0xca3b65);
            eyes(0xe9fbff);
            jewel(0.0, brow + 1.0, 1.19, light);
            glow(0.0, brow + 1.0, 3.35 + raised, light);
        }
        Strange => {
            for s in [-1.0, 1.0] {
                line(s * 4.88, -1.5, s * 5.55, -3.11, 1.55, 0xdbe5e5);
                if !codex {
                    line(s * 1.1, 1.35, s * 2.46, 0.5, 0.92, 0x342432);
                }
            }
            if wide {
                for sign in [-1.0, 1.0] {
                    let cx = sign * 9.3;
                    let cy = 1.7 + 1.5 * (phase * 2.0).cos();
                    glow(cx, cy, 5.2, light);
                    br.SetColor(&agent_color(light, 1.0));
                    rt.DrawEllipse(&ell(p(cx, cy), 3.67 * unit, 3.67 * unit), br, 0.72 * unit, None);
                    for i in 0..4 {
                        let a = phase * sign + i as f32 * std::f32::consts::FRAC_PI_2;
                        line(cx + a.cos() * 3.2, cy + a.sin() * 3.2, cx - a.sin() * 3.2, cy + a.cos() * 3.2, 0.51, light);
                    }
                }
            }
            jewel(0.0, core, 1.51, 0xe9b242);
            jewel(0.0, core, 0.91, 0x77ff93);
        }
        _ => cosmic_detail(rt, br, center, unit, codex, hero, phase, wide),
    }
}

unsafe fn hero_scene(rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, w: f32, h: f32, side: f32, hero: Hero, codex: bool, u: f32, k: f32) {
    use std::f32::consts::TAU;
    let suit = hero.style().1;
    let (x, y, angle) = suit.motion(w, side, u);
    let center = pt(x, h + y);
    let a = TAU * u;
    let (_, mid, light) = hero.colors();
    let style = redondo();
    let stroke = |p, q, d: f32, rgb, opacity: f32| {
        br.SetColor(&agent_color(rgb, opacity * k));
        rt.DrawLine(p, q, br, d * k, style.as_ref());
    };
    let spark = |p: Ponto, r: f32, opacity| {
        stroke(pt(p.x - r, p.y), pt(p.x + r, p.y), 0.9, light, opacity);
        stroke(pt(p.x, p.y - 1.45 * r), pt(p.x, p.y + 1.45 * r), 1.1, 0xffffff, opacity);
    };
    match suit {
        Suit::Rift | Suit::Storm => {
            let power = 0.5 - 0.5 * (a * 2.0).cos();
            let origin = if hero == Hero::DoctorDoom { pt(x + 13.9 * k, h + y - (2.1 + 8.9 * power) * k) } else { pt(x, h + y) };
            if suit == Suit::Rift {
                let r = (13.5 + 5.2 * power) * k;
                let orbit = |t: f32, d: f32| pt(x + d * t.cos(), h + y + d * t.sin());
                br.SetColor(&agent_color(light, 0.12 * k));
                rt.FillEllipse(&ell(center, r, r), br);
                for i in 0..24 {
                    let theta = TAU * i as f32 / 24.0 + a;
                    stroke(orbit(theta, r), orbit(theta + 0.21, r), 3.1, light, 0.17);
                    stroke(orbit(theta, r), orbit(theta + 0.205, r), 0.85, light, 0.95);
                    if i % 3 == 0 {
                        stroke(orbit(theta, r), orbit(theta + 0.13, r + 2.2 * k), 0.88, light, 0.88);
                        spark(orbit(theta, r + 2.3 * k), 1.1, power);
                    }
                }
                for i in 0..6 {
                    let t = TAU * i as f32 / 6.0 - a;
                    stroke(orbit(t, r * 0.93), orbit(t + TAU / 3.0, r * 0.93), 0.75, light, 0.65);
                }
            }
            if suit == Suit::Storm || hero == Hero::DoctorDoom {
                let charge = agent_ease((power - 0.28) / 0.5);
                let end = if suit == Suit::Storm { pt(x - 12.0 * k, h + y - 7.0 * k) } else { origin };
                let start = pt((x + 6.0 * (a * 2.0).sin()).clamp(1.0, w - 1.0), h);
                let mut prev = start;
                for i in 1..=7 {
                    let f = i as f32 / 7.0;
                    let jitter = if i == 7 { 0.0 } else { 3.6 * (i as f32 * 9.0 + (u * 42.0).floor() * 2.3).sin() };
                    let next = pt(start.x + (end.x - start.x) * f + jitter, h + (end.y - h) * f);
                    stroke(prev, next, 3.65, light, 0.26 * charge);
                    stroke(prev, next, 1.25, light, charge);
                    stroke(prev, next, 0.6, 0xffffff, charge);
                    prev = next;
                }
                spark(end, 3.6 * charge, charge);
            }
        }
        Suit::Titan => {
            let q = (u * 2.0).fract();
            let f = ((q - 0.68) / 0.3).clamp(0.0, 1.0);
            if f > 0.0 && f < 1.0 {
                let r = k * (6.0 + 16.0 * agent_ease(f));
                br.SetColor(&agent_color(light, k * (1.0 - f)));
                rt.DrawEllipse(&ell(pt(x, h + 41.0), r, r * 0.21), br, 1.4, None);
                for i in -3..=3 {
                    let dx = i as f32 * 8.0 * f;
                    spark(pt(x + dx, h + 41.0 - 9.0 * (f * std::f32::consts::PI).sin()), 1.55 * (1.0 - f), 1.0 - f);
                }
            }
            if hero == Hero::Thanos {
                for (i, color) in [0x9868ff, 0xff4534, 0x53ee8c, 0xffb449, 0xfdf58d, 0x5dddff].into_iter().enumerate() {
                    let t = a * 2.0 + i as f32 * TAU / 6.0;
                    let dot = pt(x + t.cos() * 18.8 * k, h + y + t.sin() * 14.8 * k);
                    br.SetColor(&agent_color(color, k));
                    rt.FillEllipse(&ell(dot, 1.6 * k, 1.6 * k), br);
                    spark(dot, 0.7, 0.88);
                }
            }
        }
        Suit::Ranger | Suit::Drone => {
            for j in [-1.0, 1.0] {
                if suit == Suit::Drone {
                    let t = a * 2.0;
                    let drone = pt(x + 19.0 * j * t.cos(), h + y + 14.5 * j * t.sin());
                    stroke(pt(drone.x - 2.3, drone.y), pt(drone.x + 2.3, drone.y), 2.4, mid, 1.0);
                    spark(drone, 1.5, 1.0);
                } else {
                    let f = (u * 4.0 + j * 0.14).fract();
                    let dx = j * (7.0 + f * 14.5) * k;
                    let dy = (f * 7.0 - 2.0) * k;
                    for i in -1..=1 {
                        let y = h + y + dy + i as f32 * 2.65;
                        stroke(pt(x + dx, y), pt(x + dx + 4.4 * j * k, y - 2.2 * k), 1.14, light, (1.0 - f) * 0.96);
                    }
                }
            }
        }
        Suit::Jet | Suit::Comet => {
            let comet = suit == Suit::Comet;
            if hero == Hero::SpiderMan {
                let hook = pt(w * (0.5 + side * 0.18), h);
                stroke(hook, center, 1.0, 0xf7f7ff, 0.95);
                for s in [-1.0, 1.0] {
                    stroke(hook, pt(hook.x + s * 5.6, h - 1.7), 0.84, 0xffffff, 0.94);
                    stroke(hook, pt(hook.x + s * 4.7, h + 3.0), 0.64, 0xffffff, 0.85);
                }
            }
            if hero == Hero::Wanda || hero == Hero::Vision {
                for s in [-1.0, 1.0] {
                    let radius = (14.6 + 2.4 * (a * 3.0).cos()) * k;
                    br.SetColor(&agent_color(light, 0.55 * k));
                    rt.DrawEllipse(&ell(pt(x + s * radius * 0.42, h + y), radius * 0.65, radius * 0.9), br, 0.85, None);
                }
            }
            for lane in [-1.0, 1.0] {
                let mut previous = center;
                for i in 1..=16 {
                    let t = i as f32 / 16.0;
                    let (tx, ty, _) = suit.motion(w, side, (u - t * if comet { 0.115 } else { 0.064 }).max(0.0));
                    let target = pt(tx, h + ty + lane * (3.0 + 1.6 * (a * 6.0 - t * 7.0).sin()));
                    stroke(previous, target, 2.6 * (1.1 - t), if lane < 0.0 { light } else { mid }, 0.7 * (1.0 - t));
                    previous = target;
                }
            }
            for i in 0..6 {
                let f = (u * 5.0 + i as f32 / 6.0).fract();
                let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
                let (tx, ty, _) = suit.motion(w, side, (u - f * 0.09).max(0.0));
                let pos = if comet {
                    let theta = a * 3.0 + i as f32 * TAU / 6.0;
                    pt(tx + 16.5 * theta.cos(), h + ty + 12.0 * theta.sin())
                } else {
                    pt(tx + sign * (8.0 + 1.6 * (a * 6.0 + f).sin()), h + ty + 10.0 + f * 8.0)
                };
                spark(pos, (if comet { 1.55 } else { 0.95 }) * (1.0 - f), 1.0 - f);
            }
        }
        Suit::Prism => {
            let q = (u * 3.0).fract();
            let impact = agent_ease((q - 0.46) / 0.045) * agent_ease((0.84 - q) / 0.32);
            let r = (17.0 + 1.7 * impact) * k;
            let vertex = |i: i32| {
                let t = TAU * i as f32 / 6.0;
                pt(x + r * t.sin(), h + y - r * t.cos())
            };
            for i in 0..6 {
                let (from, to) = (vertex(i), vertex(i + 1));
                stroke(from, to, 3.8, mid, 0.28 + impact * 0.25);
                stroke(from, to, 1.05, light, 0.65 + impact * 0.35);
                let f = (a * 3.0 + i as f32 * 1.04).cos().max(0.0);
                spark(from, 0.7 + f, 0.46 + f * 0.54);
            }
            let contact = vertex(3);
            if q < 0.5 {
                let offset = (1.0 - 2.0 * q) * 10.0;
                let sign = if codex { -1.0 } else { 1.0 };
                let point = pt(contact.x + offset * sign, contact.y + offset * 0.72);
                stroke(point, pt(point.x + 4.0 * sign, point.y + 2.88), 1.6, mid, agent_ease(q * 8.0));
                spark(point, 1.8, agent_ease(q * 8.0));
            } else {
                for i in -2..=2 {
                    let t = i as f32 * 0.65;
                    let radius = (q - 0.5) * 20.0;
                    let p = pt(contact.x + radius * t.sin(), contact.y + radius * t.cos());
                    spark(p, impact * 1.52, impact);
                }
            }
        }
    }
    let mut base = mat::ident();
    rt.GetTransform(&mut base);
    rt.SetTransform(&mat::mul(&mat::rot(angle, center.x, center.y), &base));
    suit_mascot(rt, br, center, k * if codex { 1.55 } else { 1.42 }, codex, hero, a, true);
    rt.SetTransform(&base);
}

fn session_suit(time: Option<f64>, activity: Activity, selected: Option<usize>, codex: bool) -> Option<(Hero, f32)> {
    if matches!(activity, Activity::Asking | Activity::Approval) {
        return None;
    }
    let ms = time.unwrap_or(0.0);
    let beat = ms.rem_euclid(18000.0);
    let phase = std::f32::consts::TAU * (ms.rem_euclid(5400.0) / 5400.0) as f32;
    if let Some(&hero) = selected.and_then(|i| HEROES.get(i)) {
        return Some((hero, phase));
    }
    if !(9000.0..13800.0).contains(&beat) {
        return None;
    }
    let index = (ms / 18000.0) as usize * 2 + usize::from(codex);
    Some((HEROES[index % HEROES.len()], phase))
}

unsafe fn power_fist(rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, center: Ponto, scale: f32, a: f32, gold: bool) {
    let grip = agent_ease((0.5 - 0.5 * (a * 2.0).cos() - 0.24) / 0.49);
    let charge = agent_ease((grip - 0.75) * 4.0);
    let tilt = -0.31 + 0.2 * grip;
    let (sn, cs) = tilt.sin_cos();
    let unit = scale * (0.89 + 0.12 * grip);
    let p = |x: f32, y: f32| pt(center.x + unit * (x * cs - y * sn), center.y + unit * (y * cs + x * sn));
    let face = |v: &[(f32, f32)], rgb| {
        let mut points = [center; 14];
        for (dst, &(x, y)) in points.iter_mut().zip(v) {
            *dst = p(x, y);
        }
        br.SetColor(&agent_color(rgb, 1.0));
        poligono(rt, br, &points[..v.len()]);
    };
    let edge = |x, y, xx, yy, w: f32, rgb| {
        br.SetColor(&agent_color(rgb, 1.0));
        rt.DrawLine(p(x, y), p(xx, yy), br, w * unit, None);
    };
    let (ink, shadow, base, sun, shine) =
        if gold { (0x30171c, 0x793716, 0xc27a28, 0xf5b947, 0xffedac) } else { (0x112919, 0x23552c, 0x479131, 0x8ecd4a, 0xbbee6b) };
    let stone = |x: f32, y: f32, r: f32, c: u32| {
        let hex = |d: f32, rgb| {
            let sx = d * r;
            let sy = 1.2 * sx;
            face(
                &[(x - sx, y), (x - sx * 0.58, y - sy), (x + sx * 0.5, y - sy), (x + sx, y), (x + sx * 0.46, y + sy), (x - sx * 0.55, y + sy)],
                rgb,
            );
        };
        hex(1.42, ink);
        hex(1.17, shine);
        hex(0.97, c);
        br.SetColor(&agent_color(0xffffff, 0.55));
        rt.FillEllipse(&ell(p(x - 0.21 * r, y - 0.46 * r), 0.43 * r * unit, 0.32 * r * unit), br);
        if charge > 0.0 {
            br.SetColor(&agent_color(c, 0.26 * charge));
            rt.FillEllipse(&ell(p(x, y), r * 1.8 * unit, r * 1.8 * unit), br);
        }
    };
    face(&[(-3.8, 1.6), (3.5, 1.0), (4.1, 6.3), (2.4, 7.0), (-3.35, 6.35)], ink);
    face(&[(-3.4, 2.6), (2.96, 1.8), (3.65, 6.0), (-2.89, 5.8)], shadow);
    face(&[(-2.85, 3.6), (0.0, 4.4), (2.85, 3.0), (2.2, 6.2), (-2.5, 5.9)], base);
    if gold {
        for y in [4.25, 5.36] {
            edge(-2.94, y, -0.18, y + 0.74, 0.53, sun);
            edge(-0.18, y + 0.74, 2.95, y - 0.28, 0.56, shine);
        }
    }
    face(&[(-5.05, -2.7), (-4.38, -4.73), (2.9, -5.68), (4.55, -3.21), (3.78, 2.52), (0.0, 4.36), (-3.64, 3.09)], ink);
    face(&[(-4.65, -2.48), (3.97, -3.82), (3.25, 2.08), (0.0, 3.85), (-3.22, 2.58)], base);
    face(&[(-4.55, -2.42), (-2.64, -1.84), (-1.23, 1.5), (-0.17, 3.75), (-3.19, 2.6)], shadow);
    face(&[(-2.6, -1.59), (3.48, -2.48), (2.77, 1.2), (0.08, 2.97)], sun);
    let gems = [0x9f43fb, 0x167aff, 0xee2843, 0xff7816];
    for (i, rgb) in gems.into_iter().enumerate() {
        let px = -3.64 + i as f32 * 2.16;
        let py = [-2.46, -3.27, -3.58, -3.17][i];
        let lift = (1.0 - grip) * [0.68, 1.36, 1.78, 1.45][i];
        let tip = py - 2.28 - lift;
        let bend = (i as f32 - 1.6) * 0.28 * (1.0 - grip);
        face(
            &[
                (px - 1.18, py + 0.68),
                (px - 1.18 + bend, tip + 0.52),
                (px - 0.7 + bend, tip),
                (px + 0.64 + bend, tip),
                (px + 1.12 + bend, tip + 0.52),
                (px + 1.12, py + 0.44),
                (px, py + 1.25),
            ],
            ink,
        );
        face(
            &[(px - 0.99, py + 0.3), (px - 0.91 + bend, tip + 0.51), (px + 0.62 + bend, tip + 0.32), (px + 0.88, py + 0.16), (px, py + 0.87)],
            base,
        );
        edge(px - 0.8 + bend, tip + 0.64, px + 0.49 + bend, tip + 0.45, 0.55, shine);
        edge(px - 0.96, py - 1.05, px + 0.86, py - 1.23, 0.33, ink);
        if gold {
            stone(px, py, 0.68, rgb);
        } else {
            edge(px - 0.68, py - 0.32, px + 0.62, py - 0.45, 0.86, sun);
        }
    }
    let thumb = 5.89 - grip * 0.9;
    face(&[(2.15, 0.41), (thumb - 0.67, -3.1), (thumb + 0.94, -2.52), (thumb + 1.15, -0.25), (3.65, 2.67), (2.03, 2.1)], ink);
    face(&[(2.52, 0.68), (thumb - 0.48, -2.72), (thumb + 0.54, -2.25), (thumb + 0.64, -0.37), (3.43, 2.12)], base);
    edge(thumb - 0.5, -2.47, thumb + 0.51, -2.05, 0.57, shine);
    if gold {
        edge(-3.54, -0.7, -2.7, 1.79, 0.4, sun);
        edge(-2.7, 1.79, -0.26, 3.13, 0.36, shine);
        stone(thumb - 0.61, 0.09, 0.86, 0x27e676);
        stone(-0.18, 0.17, 1.34, 0xffbf14);
        if charge > 0.01 {
            let r = 1.92 * charge;
            edge(-0.18 - r, 0.17, -0.18 + r, 0.17, 0.35 * charge, 0xfffee8);
            edge(-0.18, 0.17 - r, -0.18, 0.17 + r, 0.43 * charge, 0xfffee8);
        }
    }
}
