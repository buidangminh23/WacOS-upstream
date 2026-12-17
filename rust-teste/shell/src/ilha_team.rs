#[derive(Clone, Copy)]
struct TeamPose {
    x: f32,
    y: f32,
    angle: f32,
}

impl TeamPose {
    fn local(self, x: f32, y: f32) -> Ponto {
        let (s, c) = self.angle.to_radians().sin_cos();
        pt(self.x + x * c - y * s, self.y + y * c + x * s)
    }
}

fn team_pair(index: usize, selected: Option<Hero>) -> (Hero, Hero) {
    use Hero::*;
    let (left, right) = [(DoctorDoom, Strange), (IronMan, Captain), (SpiderMan, Thanos), (Thor, Hulk), (Rocket, Groot)][index % 5];
    (selected.filter(|&a| a != right).unwrap_or(left), right)
}

fn team_poses(w: f32, h: f32, index: usize, u: f32) -> [TeamPose; 2] {
    use std::f32::consts::TAU;
    let a = TAU * u;
    let cx = w * 0.5;
    let span = (w * 0.33).clamp(33.0, 57.0);
    let ease = |t: f32, len: f32| agent_ease((u - t) / len);
    let kick = |t: f32| {
        let x = (u - t).max(0.0);
        (x * 36.0).sin() * (-x * 16.0).exp()
    };
    let arc = |t: f32, len: f32| {
        let j = ((u - t) / len).clamp(0.0, 1.0);
        4.0 * j * (1.0 - j)
    };
    let pose = |x, y, angle| TeamPose { x: cx + x, y: h + y, angle };
    match index % 5 {
        0 => {
            let gather = ease(0.04, 0.17) - ease(0.21, 0.10);
            let struggle = (a * 3.0).sin() * (ease(0.27, 0.1) - ease(0.70, 0.08));
            let push = kick(0.30) * 4.0 + kick(0.76) * 14.0;
            [
                pose(-span - 5.0 * gather - push + struggle * 3.4, 27.0 + 3.6 * (a * 2.0).cos(), 9.0 * struggle - 1.6 * push),
                pose(span + 4.0 * gather + push + struggle * 3.4, 27.0 - 3.0 * (a * 2.0).cos(), 9.0 * struggle + 1.6 * push),
            ]
        }
        1 => {
            let fire = kick(0.235) + kick(0.565);
            let block = kick(0.37) + kick(0.70);
            let dodge = arc(0.41, 0.15) + arc(0.74, 0.17);
            [
                pose(-span - 8.0 * fire + 4.0 * (a * 2.0).sin(), 30.0 - 12.0 * dodge - 1.6 * a.cos(), 7.0 - 22.0 * fire - 16.0 * dodge),
                pose(span + 11.0 * block - 3.0 * (a * 2.0).sin(), 31.0 - 3.3 * block, 26.0 * block - 5.5),
            ]
        }
        2 => {
            let tug = ease(0.32, 0.10) - ease(0.65, 0.12);
            let snared = ease(0.39, 0.22) - ease(0.74, 0.13);
            let flip = ease(0.68, 0.20);
            [
                pose(-span - 7.0 * tug + 4.0 * a.sin(), 32.0 - 10.0 * arc(0.06, 0.26) - 12.0 * arc(0.64, 0.27), -17.0 * tug + 360.0 * flip),
                pose(
                    span - (span - 14.0) * snared + 6.5 * kick(0.68),
                    31.0 - 11.0 * arc(0.4, 0.34) + 2.0 * kick(0.74),
                    -21.0 * snared + 18.0 * kick(0.7),
                ),
            ]
        }
        3 | 4 => {
            let clash = index % 5 == 3;
            let ready = arc(0.12, 0.21);
            let meet = if clash { ease(0.27, 0.17) - ease(0.47, 0.21) } else { ease(0.14, 0.32) - ease(0.51, 0.22) * 0.55 };
            let recoil = if clash { kick(0.46) } else { kick(0.50) * 0.32 };
            let reach = if clash { 16.0 } else { 17.0 };
            let lane = span - (span - reach) * meet + 6.0 * ready + 11.0 * recoil;
            let air = if clash { arc(0.26, 0.39) } else { arc(0.31, 0.35) };
            let jump = if clash { 12.0 } else { 7.6 };
            let bounce = (a * 6.0).sin().abs() * ease(0.68, 0.1);
            let y = 33.0 + 2.4 * ready - jump * air - if clash { bounce } else { bounce * 5.5 };
            let tilt = 12.0 * meet - 12.0 * ready - 30.0 * recoil;
            [pose(-lane, y, tilt), pose(lane, y + 0.65 * (a * 3.0).sin(), -tilt)]
        }
        _ => unreachable!(),
    }
}

unsafe fn hero_team(rt: &ID2D1RenderTarget, br: &ID2D1SolidColorBrush, w: f32, h: f32, index: usize, u: f32, k: f32, selected: Option<Hero>) {
    use std::f32::consts::{PI, TAU};
    if k <= 0.01 {
        return;
    }
    let (left, right) = team_pair(index, selected);
    let [l, r] = team_poses(w, h, index, u);
    let scene = index % 5;
    let phase = TAU * u;
    let raised = 0.5 - 0.5 * (phase * 2.0).cos();
    let unit = k * 1.24;
    let cloud_unit = 0.86 * unit;
    let cx = w * 0.5;
    let style = redondo();
    let mix = |a: Ponto, b: Ponto, t: f32| pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
    let ease = |t: f32, d: f32| agent_ease((u - t) / d);
    let stroke = |p, q, d: f32, rgb, alpha: f32| {
        if alpha <= 0.001 || d <= 0.0 {
            return;
        }
        br.SetColor(&agent_color(rgb, alpha.min(1.0) * k));
        rt.DrawLine(p, q, br, d * k, style.as_ref());
    };
    let dot = |p, r: f32, rgb, alpha: f32| {
        if alpha <= 0.001 || r <= 0.0 {
            return;
        }
        br.SetColor(&agent_color(rgb, alpha.min(1.0) * k));
        rt.FillEllipse(&ell(p, r * k, r * k), br);
    };
    let beam = |p, q, d: f32, rgb, alpha: f32| {
        stroke(p, q, d * 4.3, rgb, alpha * 0.11);
        stroke(p, q, d * 2.3, rgb, alpha * 0.36);
        stroke(p, q, d, rgb, alpha);
        stroke(p, q, d * 0.48, 0xffffff, alpha);
    };
    let burst = |p: Ponto, time: f32, rgb, size: f32| {
        if !(0.0..1.0).contains(&time) {
            return;
        }
        let f = 1.0 - (1.0 - time).powi(2);
        let radius = size * f;
        let strength = 1.0 - time;
        dot(p, size * 0.42 * strength, rgb, 0.35 * strength);
        dot(p, size * 0.26 * strength, 0xffffff, strength);
        br.SetColor(&agent_color(rgb, 0.68 * strength * k));
        rt.DrawEllipse(&ell(p, radius, radius * 0.88), br, 1.1 * k * strength, None);
        for i in 0..10 {
            let a = i as f32 * TAU / 10.0 + 0.28;
            let end = radius * if i % 2 == 0 { 1.13 } else { 0.83 };
            let star = |t: f32| pt(p.x + a.cos() * t, p.y + a.sin() * t + 3.0 * f * f);
            stroke(star(end * (0.42 + 0.58 * f)), star(end), 1.3 * strength + 0.25, if i % 2 == 0 { rgb } else { 0xffffff }, strength);
        }
    };
    if scene >= 3 {
        for p in [l, r] {
            let ratio = ((p.y - h - 12.0) / 24.0).clamp(0.0, 1.0);
            br.SetColor(&agent_color(0x070b16, ratio * 0.48 * k));
            rt.FillEllipse(&ell(pt(p.x, h + 47.0), (4.0 + 9.0 * ratio) * k, 1.42 * k), br);
        }
    }
    if scene == 3 {
        let flash = ease(0.33, 0.105) - ease(0.47, 0.18);
        for s in [-1.0, 1.0] {
            let mut prev = pt(cx, h + 21.0);
            for i in 1..=9 {
                let f = i as f32 / 9.0;
                let noise = (i as f32 * 2.3 + (u * 31.0).floor() + s).sin();
                let next = pt(cx + s * (f * 30.0 + 4.4 * noise), h + 21.0 + f * 24.0);
                beam(prev, next, 1.05, 0x67d8ff, flash);
                prev = next;
            }
        }
    }
    let mut base = mat::ident();
    rt.GetTransform(&mut base);
    for (pose, hero, codex) in [(l, left, false), (r, right, true)] {
        let rot = mat::rot(pose.angle, pose.x, pose.y);
        let tr = if !codex && hero == Hero::Thor { mat::mul(&mat::scale(-1.0, 1.0, pose.x, pose.y), &rot) } else { rot };
        rt.SetTransform(&mat::mul(&tr, &base));
        suit_mascot(rt, br, pt(pose.x, pose.y), unit, codex, hero, phase, true);
    }
    rt.SetTransform(&base);
    match scene {
        0 => {
            let source = if left == Hero::DoctorDoom { l.local(10.52 * unit, (-1.46 - 6.7 * raised) * unit) } else { l.local(8.0 * unit, 0.0) };
            let sink = r.local(-9.3 * cloud_unit, (1.7 + 1.5 * (phase * 2.0).cos()) * cloud_unit);
            let balance = 0.5 + 0.15 * (phase * 3.0).sin() + 0.055 * (phase * 7.0).cos();
            let clash = mix(source, sink, balance);
            let force = ease(0.19, 0.12) - ease(0.755, 0.038);
            for (anchor, color) in [(source, left.colors().2), (sink, 0xffae3b)] {
                let charge = ease(0.08, 0.10) - ease(0.74, 0.09);
                dot(anchor, 5.2 * charge, color, 0.35 * charge);
                dot(anchor, 2.45 * charge, 0xffffff, charge);
                let reach = ease(0.19, 0.12);
                let impact = mix(anchor, clash, reach);
                beam(anchor, impact, 2.4 + 0.32 * (phase * 16.0).sin(), color, force);
                for i in 0..3 {
                    let t = (u * 6.0 + i as f32 / 3.0).fract();
                    dot(mix(anchor, impact, t), 1.82, color, force);
                    dot(mix(anchor, impact, t), 0.92, 0xffffff, force);
                }
            }
            let power = ease(0.29, 0.06) - ease(0.754, 0.058);
            for j in 0..7 {
                let a = phase * 3.0 + TAU * j as f32 / 7.0;
                let point = |d: f32| pt(clash.x + a.cos() * d, clash.y + a.sin() * d);
                stroke(point(3.0), point(6.9 + 1.9 * (phase * 11.0 + a).sin()), 1.15, 0xfffae2, power);
            }
            dot(clash, 4.8, 0xfff4af, power * 0.55);
            dot(clash, 3.25, 0xffffff, power);
            burst(clash, (u - 0.3) / 0.12, 0xeaffbc, 11.0);
            burst(clash, (u - 0.755) / 0.14, 0xfff1aa, 14.5);
        }
        1 => {
            let muzzle = l.local(8.0 * unit, unit);
            let shield = r.local((-12.9 - 1.05 * raised) * cloud_unit, (2.95 - 1.55 * raised) * cloud_unit);
            for start in [0.235, 0.565] {
                let dt = u - start;
                let charge = ease(start - 0.103, 0.098) - ease(start, 0.048);
                dot(muzzle, 5.5 * charge, 0x8cefff, charge * 0.48);
                dot(muzzle, 2.58 * charge, 0xe6ffff, charge);
                let t = dt / 0.135;
                if (0.0..1.0).contains(&t) {
                    let tip = mix(muzzle, shield, t);
                    beam(mix(muzzle, shield, (t - 0.44).max(0.0)), tip, 2.45, 0x69dfff, 1.0);
                    dot(tip, 2.0, 0xffffff, 1.0);
                }
                let back = (dt - 0.135) / 0.146;
                if (0.0..1.0).contains(&back) {
                    let deflect = |f: f32| pt(shield.x - (shield.x - l.x + 27.0) * f, shield.y + 9.5 * f);
                    let tip = deflect(back);
                    beam(deflect((back - 0.33).max(0.0)), tip, 2.2, 0xffcc56, 1.0 - agent_ease((back - 0.82) / 0.18));
                }
                burst(shield, (dt - 0.135) / 0.112, 0xffcf67, 11.0);
            }
        }
        2 => {
            let source = l.local(7.9 * unit, unit);
            let flex = agent_ease((raised - 0.12) / 0.78);
            let hand = r.local((-9.68 + 0.45 * flex) * cloud_unit, (1.24 - 2.58 * flex) * cloud_unit);
            let alpha = ease(0.159, 0.026) - ease(0.668, 0.045);
            let cast = ease(0.16, 0.135);
            let draw = ease(0.30, 0.1) - ease(0.57, 0.11);
            let tip = mix(source, hand, cast);
            let path = |t: f32| {
                let base = mix(source, tip, t);
                let bow = (1.0 - draw) * 7.5 + 0.8 * (phase * 12.0 - t * PI * 3.0).sin();
                pt(base.x, base.y + bow * (PI * t).sin() * cast)
            };
            for i in 0..16 {
                let f = i as f32 / 16.0;
                let p = path(f);
                let q = path(f + 0.0625);
                stroke(p, q, 2.02, 0x182e51, alpha * 0.6);
                stroke(p, q, 1.08, 0xe7faff, alpha);
                if i % 4 == 3 {
                    stroke(pt(p.x - 0.74, p.y - 1.5), pt(p.x + 0.74, p.y + 1.5), 0.67, 0xffffff, alpha);
                }
            }
            for i in 0..5 {
                let t = TAU * i as f32 / 5.0;
                let end = pt(tip.x + 4.0 * t.cos(), tip.y + 4.0 * t.sin());
                stroke(tip, end, 0.88, 0xf8ffff, alpha * cast);
            }
            burst(hand, (u - 0.294) / 0.099, 0xb4ecff, 8.7);
            burst(mix(source, hand, 0.47), (u - 0.668) / 0.094, 0xffffff, 9.0);
        }
        3 => {
            let force = ease(0.362, 0.084) - ease(0.47, 0.11);
            let hit = pt(cx, h + 21.0);
            dot(hit, 6.9, 0x88e9ff, force * 0.69);
            dot(hit, 3.5, 0xffffff, force);
            burst(hit, (u - 0.436) / 0.155, 0x89e6ff, 16.7);
            let fall = agent_ease((u - 0.637) / 0.145);
            for p in [l, r] {
                let ground = pt(p.x, h + 46.0);
                for s in [-1.0, 1.0] {
                    let x = ground.x + s * (9.0 + fall * 11.0);
                    stroke(pt(x, ground.y), pt(x + s * 4.5, ground.y - 4.1 * fall), 1.72, 0xffd997, 4.0 * fall * (1.0 - fall));
                }
            }
        }
        _ => {
            let touch = ease(0.365, 0.1) - ease(0.515, 0.12);
            for (actor, side, col) in [(l, -1.0, left.colors().2), (r, 1.0, right.colors().2)] {
                let hand = actor.local(-side * 7.0 * unit, 1.0);
                let palm = mix(hand, pt(cx + 1.63 * side, h + 20.4), touch);
                stroke(hand, palm, 3.9, 0x1c2033, touch);
                stroke(hand, palm, 2.1, col, touch);
                dot(palm, 2.2, col, touch);
            }
            burst(pt(cx, h + 20.4), (u - 0.456) / 0.115, 0xffe384, 10.0);
            let bloom = ease(0.49, 0.15) - ease(0.853, 0.099);
            let p = pt(cx, h + 20.0 - 8.0 * ease(0.5, 0.38));
            let radius = bloom * k * (6.0 + 0.6 * (phase * 7.0).sin());
            if radius > 0.06 {
                dot(p, radius * 1.48, 0xff4d91, 0.22 * bloom);
                br.SetColor(&agent_color(0xff648f, bloom));
                for s in [-1.0, 1.0] {
                    rt.FillEllipse(&ell(pt(p.x + s * radius * 0.48, p.y - radius * 0.3), radius * 0.58, radius * 0.58), br);
                }
                let hp = |x: f32, y: f32| pt(p.x + x * radius, p.y + y * radius);
                poligono(rt, br, &[hp(-1.02, -0.1), hp(0.0, -0.40), hp(1.02, -0.1), hp(0.0, 1.06)]);
                dot(hp(-0.54, -0.5), radius * 0.17, 0xffffff, bloom);
                for j in 0..6 {
                    let theta = j as f32 * TAU / 6.0 + phase;
                    dot(pt(p.x + 1.72 * radius * theta.cos(), p.y + 1.5 * radius * theta.sin()), 1.05, 0xffdf78, bloom);
                }
            }
        }
    }
}

#[cfg(test)]
mod hero_team_tests {
    use super::*;

    #[test]
    fn selected_hero_participates_without_fighting_a_duplicate() {
        for hero in HEROES {
            for scene in 0..5 {
                let (l, r) = team_pair(scene, Some(hero));
                assert!(l == hero || r == hero);
                assert_ne!(l, r);
            }
        }
    }

    #[test]
    fn teammates_approach_without_crossing_faces() {
        for scene in 0..5 {
            for w in [84.0, 125.0, 196.0] {
                for frame in 0..=540 {
                    let [l, r] = team_poses(w, 0.0, scene, frame as f32 / 540.0);
                    assert!(r.x - l.x >= 29.0);
                    for p in [l, r] {
                        assert!((15.0..=36.0).contains(&p.y));
                        assert!(p.x >= -15.0 && p.x <= w + 15.0);
                    }
                }
            }
        }
    }
}
