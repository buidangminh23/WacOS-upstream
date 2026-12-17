unsafe fn cosmic_detail(
    rt: &ID2D1RenderTarget,
    br: &ID2D1SolidColorBrush,
    center: Ponto,
    unit: f32,
    codex: bool,
    hero: Hero,
    a: f32,
    wide: bool,
) {
    let (_, _, light) = hero.colors();
    let point = |x: f32, y: f32| {
        let y = if !wide && y < -3.0 { -3.0 + (y + 3.0) * 0.5 } else { y };
        pt(center.x + unit * x, center.y + unit * y)
    };
    let style = redondo();
    let stroke = |x, y, xx, yy, width: f32, rgb| {
        br.SetColor(&agent_color(rgb, 1.0));
        rt.DrawLine(point(x, y), point(xx, yy), br, width * unit, style.as_ref());
    };
    let dot = |x, y, radius: f32, rgb| {
        br.SetColor(&agent_color(rgb, 1.0));
        rt.FillEllipse(&ell(point(x, y), radius * unit, radius * unit), br);
    };
    let plate = |v: &[(f32, f32)], rgb| {
        let mut points = [center; 16];
        for (p, &(x, y)) in points.iter_mut().zip(v) {
            *p = point(x, y);
        }
        br.SetColor(&agent_color(rgb, 1.0));
        poligono(rt, br, &points[..v.len()]);
    };
    let energy = |x, y, r: f32, rgb| {
        br.SetColor(&agent_color(rgb, 0.26));
        rt.FillEllipse(&ell(point(x, y), unit * r * 1.6, unit * r * 1.6), br);
        dot(x, y, r, rgb);
        dot(x, y, r * 0.52, 0xffffff);
    };
    let tip = |x, y, dx, dy, thickness: f32, rgb| {
        stroke(x, y, x + dx, y + dy, thickness + 0.85, 0x131827);
        stroke(x, y, x + dx, y + dy, thickness, rgb);
        stroke(x, y, x + dx, y + dy, thickness * 0.32, 0xffffff);
    };
    let bob = (3.0 * a).sin();
    let head = if codex { -6.8 } else { -5.75 };
    let eyes = if codex { 0.0 } else { -1.9 };
    let neck = if codex { 5.1 } else { 1.65 };
    let side = if wide { 8.5 } else { 7.0 };
    let gold = 0xffc354;
    let steel = 0xd6e8ff;
    let ink = 0x181729;
    match hero {
        Hero::StarLord => {
            let y = eyes;
            plate(
                &[
                    (-6.0, y - 2.1),
                    (-3.5, head - 1.1),
                    (0.0, head),
                    (3.5, head - 1.1),
                    (6.0, y - 2.1),
                    (4.7, y + 1.5),
                    (0.0, y + 3.3),
                    (-4.7, y + 1.5),
                ],
                0x30334c,
            );
            for s in [-1.0, 1.0] {
                stroke(s * 5.4, y - 1.85, s * 1.3, y - 2.75, 1.35, 0xa0a8b6);
                dot(s * 3.25, y, 2.3, ink);
                dot(s * 3.25, y, 1.75, 0xe72143);
                dot(s * 3.25 - 0.42, y - 0.38, 0.69, 0xffaea3);
                stroke(s * 5.85, y + 0.2, s * 3.3, y + 2.2, 1.35, gold);
                if wide {
                    let recoil = (a * 4.0 + s * 1.57).sin().max(0.0).powi(6);
                    let x = s * (11.45 - recoil);
                    stroke(s * 7.2, 1.6, x, -0.6, 3.0, ink);
                    stroke(x, -0.6, x, -3.6, 3.5, 0x474558);
                    stroke(x, -2.1, x, -3.45, 2.5, steel);
                    energy(x, -4.6, 0.78 + recoil * 1.25, 0x60dbff);
                }
            }
            if codex {
                stroke(-2.3, 1.65, -1.45, 2.5, 0.95, steel);
                stroke(-1.45, 2.5, -2.3, 3.35, 0.95, steel);
                stroke(0.1, 3.3, 2.3, 3.3, 0.95, steel);
            } else {
                for x in [-1.35, 0.0, 1.35] {
                    stroke(x, y + 1.15, x, y + 2.65, 0.78, steel);
                }
            }
        }
        Hero::Rocket => {
            for s in [-1.0, 1.0] {
                let x = s * (6.7 + 0.45 * bob);
                plate(&[(s * 2.1, head + 1.5), (x, head - 3.8), (s * 7.15, head + 0.1), (s * 5.7, head + 2.8)], 0x914425);
                plate(&[(s * 3.3, head + 1.0), (x, head - 2.5), (s * 5.5, head + 1.8)], 0xffca88);
                stroke(s * 5.65, eyes - 0.45, s * 2.5, eyes + 0.45, 2.68, 0x332336);
                stroke(s * 5.8, eyes - 1.9, s * 2.5, eyes - 1.08, 1.16, 0xffe9ca);
                if !codex {
                    dot(s * 3.48, eyes, 0.73, 0xffffff);
                }
                stroke(s * 6.1, eyes + 0.9, s * 4.35, eyes + 1.7, 1.1, 0xffdbab);
            }
            if codex {
                stroke(-3.7, -1.45, -2.5, 0.0, 0.92, 0xffffff);
                stroke(-2.5, 0.0, -3.7, 1.35, 0.92, 0xffffff);
                stroke(1.8, 1.45, 4.5, 1.45, 0.92, 0xffffff);
            }
            dot(0.0, eyes + 1.55, 1.06, ink);
            if wide {
                let y = 2.4 + bob;
                stroke(7.1, y + 1.8, 11.6, y - 0.5, 4.4, ink);
                stroke(7.6, y + 0.55, 11.6, y - 1.45, 1.1, gold);
                energy(12.0, y - 0.4, 1.27, 0x60e6ff);
                for n in 0..4 {
                    let t = n as f32;
                    dot(-6.4 - 1.52 * t, 4.3 - 0.5 * t * t + 0.5 * t * bob, 2.12, if n % 2 == 0 { 0x563934 } else { 0xe8934d });
                }
            }
        }
        Hero::Groot => {
            for (x, offset) in [(-4.25, 1.4), (-2.2, 3.2), (0.0, 2.15), (2.2, 4.1), (4.3, 1.9)] {
                let y = head - offset;
                let tx = x * 1.16;
                stroke(x, head + 1.45, tx, y, 2.73, 0x714023);
                stroke(x - 0.5, head + 1.1, tx - 0.5, y, 1.16, 0xe29755);
                if offset > 3.0 {
                    stroke(tx, y, tx + 1.62 + bob * 0.52, y - 0.36, 1.56, 0x91dc55);
                }
            }
            for s in [-1.0, 1.0] {
                stroke(5.1 * s, head + 0.35, 6.05 * s, neck - 0.72, 1.53, 0x995935);
                if wide {
                    let x = s * (10.15 + bob);
                    stroke(7.0 * s, 2.1, x, -0.15, 2.23, 0x9b5927);
                    stroke(x, -0.15, x + s * 1.1, -3.3 - bob, 1.43, 0xe4a05c);
                    stroke(x, -0.15, x + s * 2.5, -0.6, 1.21, 0xe4a05c);
                    dot(x + s * 1.12, -3.3 - bob, 1.05, 0x8cdd51);
                }
            }
        }
        Hero::Drax => {
            for s in [-1.0, 1.0] {
                let red = 0xed343d;
                stroke(s * 1.7, head - 0.44, s * 4.8, head + 0.3, 1.48, red);
                stroke(s * 4.8, head + 0.3, s * 5.6, eyes + 0.2, 1.25, red);
                stroke(s * 4.33, eyes + 1.41, s * 6.52, eyes - 0.85, 1.05, red);
                stroke(s * 3.1, head - 0.1, s * 2.35, head + 1.47, 0.87, red);
                if wide {
                    let x = s * (10.75 + 1.27 * bob);
                    stroke(s * 8.5, 4.9, s * 8.95, 1.35, 1.62, ink);
                    tip(s * 9.0, 1.35, x - s * 9.0, -6.2, 1.54, steel);
                    stroke(s * 7.85, 1.2, s * 10.32, 1.94, 0.95, red);
                }
            }
        }
        Hero::Mantis => {
            for s in [-1.0, 1.0] {
                let x = s * (5.52 + 0.89 * bob);
                stroke(s * 1.88, head + 1.25, s * 3.13, -9.13, 0.92, 0x5fa79e);
                stroke(s * 3.13, -9.13, x, -10.25, 0.92, 0x8cefd2);
                energy(x, -10.25, 1.02 + 0.22 * bob, 0x77ffce);
                plate(
                    &[
                        (0.0, head - 0.6),
                        (s * 4.7, head - 0.2),
                        (s * 6.6, head + 1.48),
                        (s * side, neck + 0.72),
                        (s * 5.44, neck - 0.2),
                        (s * 4.7, head + 1.86),
                    ],
                    0x1d1a37,
                );
                stroke(s * 5.9, head + 1.55, s * 6.68, neck - 1.6, 0.7, 0x526086);
                if wide {
                    for n in 0..3 {
                        let theta = a * 2.0 + n as f32 * 2.0944;
                        energy(s * (10.35 + 1.76 * theta.cos()), 1.1 + 2.5 * theta.sin(), 0.73, light);
                    }
                }
            }
        }
        Hero::Gamora | Hero::BlackWidow | Hero::Bucky => {
            let (base, shine, ends) = match hero {
                Hero::Gamora => (0x311330, 0xc82e6c, 0xff4f88),
                Hero::BlackWidow => (0xb47233, 0xffe6a1, 0xffbf62),
                _ => (0x3b2330, 0x9f6352, 0x714039),
            };
            let hem = if matches!(hero, Hero::BlackWidow) { eyes + 2.46 } else { neck + 1.37 };
            for s in [-1.0, 1.0] {
                let dx = if wide { bob * 0.85 } else { bob * 0.25 };
                let x = s * side + dx;
                plate(
                    &[
                        (-1.5, head - 1.43),
                        (s * 4.24, head - 1.14),
                        (s * 6.4, head + 0.7),
                        (x, hem - 0.15),
                        (s * 5.65, hem + 0.39),
                        (s * 5.04, head + 2.34),
                        (-1.5, head + 0.85),
                    ],
                    base,
                );
                plate(
                    &[(-1.5, head - 1.43), (s * 4.05, head - 1.14), (s * 6.1, head + 0.87), (s * 4.09, head + 1.34), (-1.5, head + 0.12)],
                    shine,
                );
                plate(&[(s * 6.1, head + 0.87), (x, hem - 0.15), (s * 5.65, hem + 0.39)], ends);
                if matches!(hero, Hero::Gamora) {
                    stroke(s * 4.9, eyes + 1.1, s * 3.74, eyes + 1.94, 0.86, 0x95fa85);
                    if wide && s > 0.0 {
                        stroke(8.78, 4.85, 9.5, 0.94, 1.68, ink);
                        tip(9.5, 0.94, 2.9 + bob, -9.74, 1.53, 0x99f3d0);
                        stroke(8.07, 0.43, 10.96, 1.16, 1.19, gold);
                    }
                } else if matches!(hero, Hero::Bucky) && s < 0.0 {
                    let x = if wide { -9.82 + 0.89 * bob } else { -6.69 };
                    stroke(-6.0, 1.6, x, 2.88, 3.7, 0x536e92);
                    for j in 0..3 {
                        stroke(x + 0.3, 1.1 + 1.24 * j as f32, x + 1.62, 1.64 + 1.24 * j as f32, 0.65, steel);
                    }
                    dot(x, 2.2, 1.08, 0xed2833);
                    if wide {
                        energy(x, 2.2, 0.9 + 0.36 * bob, 0x86c6ff);
                    }
                } else if matches!(hero, Hero::BlackWidow) {
                    if wide {
                        let tilt = (a * 3.0 + s * 1.57).sin();
                        tip(s * 9.35, 1.89, s * (1.56 + tilt * 1.45), -8.4, 1.24, 0x3989ff);
                        stroke(s * 8.94, 4.28, s * 9.35, 1.89, 1.74, ink);
                        energy(s * (10.91 + tilt * 1.45), -6.51, 0.9, 0x55cfff);
                    }
                    stroke(s * 1.12, neck + 0.3, -s * 1.12, neck + 2.18, 0.83, 0xfb3148);
                }
            }
        }
        Hero::Nebula => {
            plate(
                &[
                    (-6.5, head + 1.13),
                    (-2.2, head - 0.9),
                    (2.86, head - 0.6),
                    (5.71, head + 0.51),
                    (6.16, eyes - 0.17),
                    (3.25, eyes - 1.64),
                    (-0.95, head + 1.7),
                    (-3.22, eyes - 1.38),
                ],
                0x865fd3,
            );
            plate(
                &[(-5.42, head), (-2.0, head - 0.82), (-1.5, head + 1.96), (-4.33, eyes - 1.3), (-5.13, eyes + 1.39), (-6.63, eyes + 1.64)],
                0x86beda,
            );
            stroke(-4.88, head + 0.87, -2.68, head + 0.35, 0.84, steel);
            dot(-5.6, eyes - 0.4, 1.08, ink);
            energy(-5.6, eyes - 0.4, 0.72 + bob * 0.17, 0xff6156);
            if wide {
                let f = 2.9 * bob;
                tip(9.8 + f, -7.9, -f, 10.2, 1.43, 0xaf7afe);
                stroke(9.8, 2.3, 9.8 - 0.36 * f, 5.96, 1.73, steel);
                energy(9.8 + f, -7.9, 1.23, 0xbd7fff);
            }
        }
        Hero::Shuri => {
            for s in [-1.0, 1.0] {
                dot(s * 3.69, head - 0.83, 2.64, 0x2e1d32);
                stroke(s * 2.45, head - 1.62, s * 4.33, head - 2.36, 0.72, 0x815874);
                stroke(s * 2.07, head + 0.75, s * 5.27, head + 0.34, 1.14, gold);
                for n in 0..3 {
                    dot(s * (3.2 + 0.8 * n as f32), eyes + 1.54 - 0.3 * n as f32, 0.38, 0xfff8d9);
                }
                if wide {
                    let x = s * (9.7 + 0.9 * bob);
                    plate(&[(x - 3.1, -2.15), (x, -0.46), (x + 3.1, -2.15), (x + 2.38, 3.31), (x, 4.9), (x - 2.38, 3.31)], 0x292345);
                    for sign in [-1.0, 1.0] {
                        stroke(x + sign * 1.78, 0.14, x + sign * 0.51, 0.85, 0.66, steel);
                    }
                    energy(x, 2.45, 1.16 + 0.38 * bob, 0x60e8ff);
                }
            }
            for i in -1..=1 {
                dot(0.0, head + 0.94 + i as f32 * 1.18, 0.49, 0xfff8d9);
            }
        }
        Hero::Okoye => {
            for s in [-1.0, 1.0] {
                stroke(s * 0.75, head - 0.48, s * 4.2, head + 0.53, 1.08, gold);
                stroke(s * 4.2, head + 0.53, s * 5.4, head + 1.83, 0.89, 0xffdc95);
                for j in 0..3 {
                    let y = neck + 0.7 * j as f32;
                    stroke(s * 4.5, y - 0.93, 0.0, y + 0.73, 0.61, if j == 1 { 0x99511c } else { gold });
                }
                dot(s * 5.92, neck - 0.51, 1.11, 0xe73128);
            }
            if wide {
                let x = 10.21 + 1.28 * bob;
                stroke(9.38, 8.3, x, -5.64, 1.35, ink);
                stroke(9.4, 8.3, x, -5.64, 0.7, gold);
                plate(&[(x, -11.44), (x - 1.8, -6.83), (x, -4.77), (x + 1.8, -6.83)], steel);
                plate(&[(x, -11.44), (x, -4.77), (x + 1.8, -6.83)], 0x65819a);
                dot(x, -5.32, 0.9, gold);
            }
        }
        Hero::Wong => {
            plate(
                &[
                    (-5.9, head + 2.18),
                    (-4.65, head - 0.36),
                    (-2.39, head - 1.13),
                    (3.27, head - 1.18),
                    (5.35, head + 0.03),
                    (5.67, head + 2.19),
                    (3.7, head + 1.06),
                    (-4.2, head + 1.18),
                ],
                0x231d35,
            );
            stroke(-4.7, neck - 0.52, 1.28, neck + 1.97, 1.68, 0x872856);
            stroke(4.79, neck - 0.62, -1.52, neck + 2.2, 1.48, gold);
            if wide {
                let x = -9.43 + 0.45 * bob;
                let y = -0.58 + bob;
                for r in [2.33, 3.66] {
                    br.SetColor(&agent_color(0xffab30, 1.0));
                    rt.DrawEllipse(&ell(point(x, y), unit * r, unit * r), br, unit * 0.74, None);
                }
                for i in 0..6 {
                    let t = a * 2.0 + i as f32 * std::f32::consts::TAU / 6.0;
                    stroke(x + 2.98 * t.cos(), y + 2.98 * t.sin(), x + 3.97 * t.cos(), y + 3.97 * t.sin(), 0.74, 0xffec90);
                }
                energy(x, y, 1.42, 0xff770f);
                tip(8.4, 3.75, 3.7 + bob, -9.6, 1.34, 0xffa530);
            }
        }
        _ => {}
    }
}
