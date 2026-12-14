use super::*;

pub(super) fn render(f: &mut Frame, area: Rect, app: &App) {
    if let State::Error(error) = app.state {
        f.render_widget(
            Line::from(format!(
                "{} ERROR {error}   {}/s",
                if app.dirty() { "*" } else { "" },
                app.speed.rate()
            ))
            .red()
            .bold(),
            area,
        );
        return;
    }
    let status = status(app.state);
    let steps = app.interpreter.total_step_count();
    let speed = app.speed.rate();
    let status_color = match app.motion.scene() {
        Some((Scene::Pause, t)) => glow::blend(glow::GOLD, MINT, t),
        _ => MINT,
    };
    let wide = area.width >= 40;
    let width = usize::from(area.width);
    let marker = if app.dirty() { "*" } else { "" };
    let mut right = vec![format!("{status:<7}").fg(status_color).bold()];
    if wide {
        right.push(format!("  {steps:>7}").fg(MINT).bold());
        right.push(if steps == 1 { " step   " } else { " steps  " }.fg(MUTED));
    } else {
        right.push(format!(" {steps:>6} ").fg(MINT).bold());
    }
    let mut stats = Line::from(right);
    if stats.width() + 6 + marker.len() + 2 <= width {
        stats.push_span(format!("{speed:>3}").fg(MINT).bold());
        stats.push_span("/s ".fg(MUTED));
    }
    let left = width.saturating_sub(stats.width());
    f.buffer_mut().set_style(area, Style::new().bg(PANEL));
    f.render_widget(stats.right_aligned(), area);
    if left >= 13
        && let Some((Scene::Intro, t)) = app.motion.scene()
        && t < 0.8
    {
        let reach = (left as u16 - 2).min(25);
        for (i, c) in "><+-.,[]".chars().enumerate() {
            let dx = (f32::from(reach) * (i + 1) as f32 / 8. * (1. - t / 0.8).powi(2)) as u16;
            f.buffer_mut()[(1 + dx, area.y)].set_char(c).set_fg(MINT);
        }
        return;
    }
    let mut title = if left >= 20 {
        Line::from(vec![" ▟▛ ".fg(MINT), "termbf  ".bold()])
    } else {
        Line::from(" ")
    };
    let room = left.saturating_sub(title.width() + 1 + marker.len());
    if room >= 3 {
        title.push_span(name_tail(&app.document.name, room).fg(MUTED));
    }
    title.push_span(marker.yellow().bold());
    f.render_widget(
        title,
        Rect {
            width: left as u16,
            ..area
        },
    );
}
