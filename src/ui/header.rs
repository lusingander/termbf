use super::*;

use crate::interpreter::{RuntimeError, RuntimeErrorKind};

fn diagnostic(error: RuntimeError, width: usize, dirty: bool, speed: u64) -> String {
    let prefix = if dirty { "*" } else { " " };
    let full = format!("{prefix}ERROR {error}");
    let rate = format!("   {speed}/s");
    if full.width() + rate.width() < width {
        return full + &rate;
    }
    if full.width() < width {
        return full;
    }
    let cause = match error.kind {
        RuntimeErrorKind::LeftBound => "Left bound",
        RuntimeErrorKind::RightBound => "Right bound",
        RuntimeErrorKind::CellOverflow => "Cell >255",
        RuntimeErrorKind::CellUnderflow => "Cell <0",
        RuntimeErrorKind::OutputLimit => "Output full",
        RuntimeErrorKind::OutputAllocation => "Out of RAM",
        RuntimeErrorKind::StepOverflow => "Step limit",
    };
    let pos = format!("{}:{}", error.position.line + 1, error.position.column + 1);
    let compact = format!("{prefix}ERROR {pos}  {cause}");
    if compact.width() < width {
        return compact;
    }
    let room = width.saturating_sub(cause.width() + 5);
    format!("{prefix}! {} {cause}", name_tail(&pos, room))
}

pub(super) fn render(f: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    if let State::Error(error) = app.state {
        f.render_widget(
            Line::from(diagnostic(
                error,
                area.width.into(),
                app.dirty(),
                app.speed.rate(),
            ))
            .fg(theme.error)
            .bold(),
            area,
        );
        return;
    }
    let status = status(app.state);
    let steps = app.interpreter.total_step_count();
    let speed = app.speed.rate();
    let status_color = match app.motion.scene() {
        Some((Scene::Pause, t)) => glow::blend(theme.text, theme.accent, t),
        _ => theme.accent,
    };
    let wide = area.width >= 40;
    let width = usize::from(area.width);
    let marker = if app.dirty() { "*" } else { "" };
    let mut right = vec![format!("{status:<7}").fg(status_color).bold()];
    if wide {
        right.push(format!("  {steps:>7}").fg(theme.text).bold());
        right.push(if steps == 1 { " step   " } else { " steps  " }.fg(theme.muted));
    } else {
        right.push(format!(" {steps:>6} ").fg(theme.text).bold());
    }
    let mut stats = Line::from(right);
    if stats.width() + 6 + marker.len() + 2 <= width {
        stats.push_span(format!("{speed:>3}").fg(theme.text).bold());
        stats.push_span("/s ".fg(theme.muted));
    }
    let left = width.saturating_sub(stats.width());
    f.buffer_mut().set_style(area, Style::new().bg(theme.panel));
    f.render_widget(stats.right_aligned(), area);
    if left >= 13
        && let Some((Scene::Intro, t)) = app.motion.scene()
        && t < 0.8
    {
        let reach = (left as u16 - 2).min(25);
        for (i, c) in "><+-.,[]".chars().enumerate() {
            let dx = (f32::from(reach) * (i + 1) as f32 / 8. * (1. - t / 0.8).powi(2)) as u16;
            f.buffer_mut()[(1 + dx, area.y)]
                .set_char(c)
                .set_fg(theme.accent);
        }
        return;
    }
    let mut title = if left >= 20 {
        Line::from(vec![" ▟▛ ".fg(theme.accent), "termbf  ".bold()])
    } else {
        Line::from(" ")
    };
    let room = left.saturating_sub(title.width() + 1 + marker.len());
    if room >= 3 {
        title.push_span(name_tail(&app.document.name, room).fg(theme.muted));
    }
    title.push_span(marker.fg(theme.notice).bold());
    f.render_widget(
        title,
        Rect {
            width: left as u16,
            ..area
        },
    );
}
