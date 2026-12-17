use crate::ia_uso::{Resumo, Sessao};

fn session_url(codex: bool, raw: &str) -> Option<String> {
    let id = if codex && raw.starts_with("rollout-") {
        raw.get(raw.len().checked_sub(36)?..)?
    } else {
        raw
    };
    if id.len() != 36 || !id.bytes().enumerate().all(|(i, c)| {
        if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() }
    }) {
        return None;
    }
    Some(if codex { format!("codex://threads/{id}") } else { format!("claude://code/continue?session={id}") })
}

fn session_action(action: i32) {
    let p = pag();
    match action {
        0 | 1 => {
            p.sessions = action == 0;
            p.first_session = 0;
            p.dir = 0.0;
            p.at = if anim::reduce_motion() { -1e9 } else { anim::now() };
        }
        2 => p.previews = !p.previews,
        3 => return session_scroll(-2),
        4 => return session_scroll(2),
        5 | 6 => {
            if let Some(url) = p.session_links[action as usize - 5].as_deref() {
                shell::abrir(Some("open"), url, "", "", SW_SHOWNORMAL);
            }
            return;
        }
        _ => return,
    }
    start_frames();
}

fn session_scroll(delta: i32) {
    let p = pag();
    let next = p.first_session.saturating_add_signed(delta as isize).min(p.session_count.saturating_sub(2));
    if next != p.first_session {
        p.first_session = next;
        start_frames();
    }
}

unsafe fn session_controls(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, right: f32, cy: f32) {
    let count = if pag().sessions { 3 } else { 2 };
    let left = right - count as f32 * 30.0 - 6.0;
    pag_capsula(dc, br, rf(left, cy - 12.5, right, cy + 12.5), 0.09);
    for i in 0..count {
        let x = left + 18.0 + 30.0 * i as f32;
        let hit = around(x, cy, 30.0, 25.0);
        let hot = hover(HitId::PagSessions, i);
        let selected = i == if pag().sessions { 0 } else { 1 };
        if selected || hot {
            pag_capsula(dc, br, around(x, cy, 29.0, 20.0), if selected { 0.20 } else { 0.10 });
        }
        let ink = if selected || hot { WHITE } else { col(0.75, 0.77, 0.8, 1.0) };
        if i < 2 {
            sym(dc, br, if i == 0 { "list.bullet" } else { "chart.bar.fill" }, around(x, cy, 13.0, 13.0), ink);
        } else {
            br.SetColor(&tinta(&ink));
            dc.DrawEllipse(&ell(pt(x, cy), 6.75, 4.25), br, 1.18, None);
            dc.FillEllipse(&ell(pt(x, cy), 2.16, 2.16), br);
            if !pag().previews {
                dc.DrawLine(pt(x - 5.6, cy - 5.8), pt(x + 5.6, cy + 5.8), br, 1.55, redondo().as_ref());
            }
        }
        add_hit(HitId::PagSessions, hit, i);
    }
}

fn session_type(size: u32, trailing: bool) -> IDWriteTextFormat {
    static FORMATS: Global<Option<HashMap<(u32, bool), IDWriteTextFormat>>> = Global::new(None);
    FORMATS
        .get()
        .get_or_insert_with(HashMap::new)
        .entry((size, trailing))
        .or_insert_with(|| unsafe {
            let tf = ui::format_face("Consolas", size as f32 * 0.1, DWRITE_FONT_WEIGHT_BOLD);
            if trailing {
                let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            }
            let sign = ui::dw().CreateEllipsisTrimmingSign(&tf).ok();
            let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let _ = tf.SetTrimming(&cut, sign.as_ref());
            tf
        })
        .clone()
}

fn example_history() -> Resumo {
    use crate::ia_uso::{Limite, Provedor, ROT_5H};
    let mut summary = Resumo { agora: 90000, ..Default::default() };
    summary.codex =
        Some(Provedor { nome: "Codex", limites: vec![Limite { rotulo: ROT_5H, usado: 68.0, ..Default::default() }], ..Default::default() });
    for (id, provider, title, project, model, turns, age, line) in [
        ("b", "Codex", "Monitoring Codex", "api-server", "gpt-6.3-astra", 3, 21, "All services are responding. The last health check passed."),
        (
            "a",
            "Claude Code",
            "Refactor the parser",
            "my-app",
            "claude-opus-4-8",
            12,
            390,
            "The parser now handles nested expressions and empty input.",
        ),
        ("c", "Codex", "Set up the desktop client", "desktop", "gpt-6.3-astra", 7, 79200, "The desktop client is ready to try."),
    ] {
        summary.history.push(Sessao {
            id: id.into(),
            provedor: provider,
            titulo: title.into(),
            projeto: project.into(),
            modelo: Some(model.into()),
            turns,
            ultimo: summary.agora - age,
            preview: line.into(),
            ..Default::default()
        });
    }
    summary
}

fn same_session(v: &Viva, x: &Sessao) -> bool {
    !x.id.is_empty()
        && v.codex == (x.provedor == "Codex")
        && (v.id == x.id || (v.codex && v.id.strip_suffix(&x.id).is_some_and(|prefix| prefix.starts_with("rollout-") && prefix.ends_with('-'))))
}

fn session_rows<'a>(active: &'a [Viva], history: &'a [Sessao]) -> Vec<(Option<&'a Viva>, Option<&'a Sessao>)> {
    let mut rows: Vec<_> = active.iter().map(|v| (Some(v), history.iter().find(|x| same_session(v, x)))).collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.0.map(activity_priority)));
    rows.extend(history.iter().filter(|x| !active.iter().any(|v| same_session(v, x))).map(|x| (None, Some(x))));
    rows
}

unsafe fn session_list(dc: &ID2D1DeviceContext, br: &ID2D1SolidColorBrush, b: RectF) {
    let state = s();
    let summary = if crate::foto::exemplo() { Some(std::sync::Arc::new(example_history())) } else { crate::ia_uso::notch_summary() };
    let active = &state.cl.vivas;
    let history = summary.as_ref().map_or(&[][..], |r| r.history.as_slice());
    let rows = session_rows(active, history);
    let p = pag();
    p.session_count = rows.len();
    p.session_links = [None, None];
    p.first_session = p.first_session.min(rows.len().saturating_sub(2));
    let (left, right) = (b.left + 19.0, b.right - 19.0);
    let waiting = active.iter().filter(|v| activity_priority(v).0).count();
    let header = if waiting > 0 {
        format!("{} · {waiting}", tr("Aguardando"))
    } else if !active.is_empty() {
        format!("{} · {}/{}", tr("Trabalhando"), active.len(), rows.len())
    } else if summary.is_none() {
        tr("Lendo…")
    } else {
        format!("{} · {}", tr("Tudo em dia"), rows.len())
    };
    text(
        dc,
        br,
        &header,
        &session_type(140, false),
        rf(left, b.top, right - 144.0, b.top + 21.0),
        if waiting > 0 { agent_color(0xffd16f, 1.0) } else { WHITE },
    );
    let codex_used = summary
        .as_ref()
        .and_then(|r| r.codex.as_ref())
        .and_then(|c| c.limites.iter().find(|limit| limit.rotulo == crate::ia_uso::ROT_5H))
        .map(|limit| limit.usado);
    let claude_used = state.cl.limite_5h.map(|l| l.pct as f64);
    let mut x = right;
    for (codex, value) in [(true, codex_used), (false, claude_used)] {
        if let Some(pct) = value {
            let badge = rf(x - 59.0, b.top + 1.0, x, b.top + 21.0);
            pag_capsula(dc, br, badge, 0.085);
            agent_logo(dc, br, codex, pt(x - 47.0, b.top + 11.0), 12.0);
            text(dc, br, &crate::ia_uso::pct(pct), &session_type(117, true), rf(x - 41.0, b.top, x - 7.0, b.top + 22.0), WHITE);
            x -= 65.0;
        }
    }
    if rows.is_empty() {
        if summary.is_some() {
            text(dc, br, &tr("Nenhuma sessão nas últimas 24 h"), &fonts().sub_c, rf(left, b.top + 52.0, right, b.top + 90.0), GRAY);
        }
        return;
    }
    let t = claude_tempo();
    let now = claude_agora_ms();
    let mono = session_type(116, false);
    let title = session_type(132, false);
    let detail = fonte_painel(11.4, DWRITE_FONT_WEIGHT_NORMAL);
    let model_font = session_type(112, true);
    let muted = agent_color(0xa8acb7, 1.0);
    let green = agent_color(0x81ef96, 1.0);
    let cyan = agent_color(0x67d7ff, 1.0);
    for (index, &(live, info)) in rows.iter().skip(p.first_session).take(2).enumerate() {
        let y = b.top + 26.0 + index as f32 * 63.0;
        let codex = live.map_or_else(|| info.is_some_and(|x| x.provedor == "Codex"), |v| v.codex);
        let id = info.map(|x| x.id.as_str()).or_else(|| live.map(|v| v.id.as_str())).unwrap_or_default();
        p.session_links[index] = session_url(codex, id);
        if p.session_links[index].is_some() {
            let arg = 5 + index as i32;
            let bounds = rf(left - 6.0, y - 4.0, right + 6.0, y + 54.0);
            if hover(HitId::PagSessions, arg) {
                br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.075)));
                dc.FillRoundedRectangle(&comum::rr(bounds, 9.0, 9.0), br);
            }
            add_hit(HitId::PagSessions, bounds, arg);
        }
        let cx = left + 14.0;
        if let Some(v) = live {
            session_mascot(dc, br, v, cx, y + 34.5, 1.62, t, Gesto::Trabalha);
        } else if codex {
            codex_cloud(dc, br, pt(cx, y + 26.0), 20.0, &AgentPose::default());
        } else {
            state.clawd.draw(dc, Clawd::Still, 0, pt(cx, y + 26.0), 25.0, 17.0);
        }
        let start = left + 36.0;
        let provider = if codex { "Codex" } else { "Claude" };
        let name = info
            .map(|x| x.titulo.as_str())
            .filter(|s| !s.is_empty() && info.is_some_and(|x| s != &x.projeto))
            .or_else(|| live.map(|v| v.nome.as_str()).filter(|s| !s.is_empty()))
            .or_else(|| info.map(|x| x.titulo.as_str()).filter(|s| !s.is_empty()))
            .unwrap_or(provider);
        let project = info
            .map(|x| x.projeto.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| live.map(|v| v.projeto.as_str()).filter(|s| !s.is_empty()))
            .unwrap_or(provider);
        let status = live.map(|v| activity_label(v.activity));
        let accent = if live.is_some_and(|v| activity_priority(v).0) { agent_color(0xffd16f, 1.0) } else { green };
        sym(dc, br, "folder.fill", around(start + 5.8, y + 8.0, 11.6, 11.6), accent);
        text(dc, br, if p.previews { name } else { provider }, &title, rf(start + 16.0, y - 1.0, right, y + 17.0), accent);
        let mut meta = if p.previews { format!("↑ {project}") } else { format!("↑ {}", index + p.first_session + 1) };
        if let Some(turns) = info.map(|x| x.turns).filter(|n| *n > 0) {
            meta.push_str(&format!(" / {turns}"));
        }
        if let Some(ref label) = status {
            meta.push_str(&format!(" · {label}"));
        }
        let age = if let Some(v) = live {
            claude_dur(now - v.desde_ms)
        } else {
            let seconds = summary.as_ref().map_or(0, |r| r.agora) - info.map_or(0, |x| x.ultimo);
            if seconds >= 3600 {
                format!("{}h", seconds / 3600)
            } else if seconds >= 60 {
                format!("{}m", seconds / 60)
            } else {
                tr("agora")
            }
        };
        let model = info.and_then(|x| x.modelo.as_deref()).filter(|m| !m.is_empty()).unwrap_or(provider);
        let age_x = right - (age.chars().count() as f32 * 6.2 + 15.0).max(34.0);
        text(dc, br, &meta, &mono, rf(start, y + 16.0, right - 203.0, y + 33.0), muted);
        text(dc, br, model, &model_font, rf(right - 199.0, y + 16.0, age_x - 2.0, y + 33.0), cyan);
        text(dc, br, &format!("· {age}"), &model_font, rf(age_x, y + 16.0, right, y + 33.0), muted);
        let preview = info.filter(|_| p.previews).map(|x| x.preview.as_str()).filter(|s| !s.is_empty());
        let line = preview.or(status.as_deref()).unwrap_or(provider);
        let edge = if rows.len() > 2 { right - 28.0 } else { right };
        text(dc, br, line, &detail, rf(start, y + 33.0, edge, y + 50.0), if preview.is_some() { agent_color(0xe1e3e8, 1.0) } else { muted });
        if index == 0 && rows.len() > 1 {
            br.SetColor(&tinta(&col(1.0, 1.0, 1.0, 0.09)));
            dc.FillRectangle(&rf(start, y + 55.0, right, y + 55.7), br);
        }
        if (index == 0 && p.first_session > 0) || (index == 1 && p.first_session + 2 < rows.len()) {
            let arg = index as i32 + 3;
            let (x, cy) = (right - 10.0, y + 42.0);
            let button = around(x, cy, 21.0, 21.0);
            pag_capsula(dc, br, button, if hover(HitId::PagSessions, arg) { 0.21 } else { 0.10 });
            let direction = if index == 0 { -1.0 } else { 1.0 };
            br.SetColor(&tinta(&WHITE));
            for side in [-1.0, 1.0] {
                dc.DrawLine(pt(x + side * 3.7, cy - direction * 1.7), pt(x, cy + direction * 1.7), br, 1.65, redondo().as_ref());
            }
            add_hit(HitId::PagSessions, around(x, cy, 25.0, 25.0), arg);
        }
    }
}

#[cfg(test)]
mod session_list_tests {
    use super::*;

    #[test]
    fn links_only_open_valid_session_ids() {
        let id = "01234567-89ab-cdef-0123-456789abcdef";
        assert_eq!(session_url(true, &format!("rollout-2026-12-17-{id}")), Some(format!("codex://threads/{id}")));
        assert_eq!(session_url(false, id), Some(format!("claude://code/continue?session={id}")));
        assert!(session_url(true, "rollout-").is_none());
        assert!(session_url(false, &format!("{id}&extra")).is_none());
        assert!(session_url(true, &id.replace('-', "/")).is_none());
    }

    #[test]
    fn matches_codex_rollouts_only_for_the_same_provider() {
        let live = Viva { id: "rollout-2026-12-17-thread".into(), codex: true, ..Default::default() };
        let mut item = Sessao { id: "thread".into(), provedor: "Codex", ..Default::default() };
        assert!(same_session(&live, &item));
        item.provedor = "Claude Code";
        assert!(!same_session(&live, &item));
        item.provedor = "Codex";
        item.id = "read".into();
        assert!(!same_session(&live, &item));
    }

    #[test]
    fn waiting_precedes_recent_work_without_duplicating_history() {
        let running = Viva { id: "b".into(), codex: true, activity_ms: 100, ..Default::default() };
        let waiting = Viva { id: "a".into(), activity: Activity::Approval, ..Default::default() };
        let history = example_history();
        let active = [running, waiting];
        let rows = session_rows(&active, &history.history);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].0.unwrap().id, "a");
        assert_eq!(rows[0].1.unwrap().turns, 12);
        assert_eq!(rows[1].1.unwrap().id, "b");
        assert!(rows[2].0.is_none());
        assert_eq!(rows[2].1.unwrap().id, "c");
    }
}
