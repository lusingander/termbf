use super::*;

pub(super) type Hint = (&'static str, &'static str);

pub(super) fn key(
    theme: &ColorTheme,
    text: impl Into<std::borrow::Cow<'static, str>>,
) -> Span<'static> {
    Span::raw(text).fg(theme.secondary).bold()
}

type RankedHint = (&'static str, &'static str, u8);

// Reserve Help first. Drop the lowest priority action, last one first on ties.
pub(super) fn playback_bar(
    theme: &ColorTheme,
    width: u16,
    mut actions: Vec<RankedHint>,
) -> Line<'static> {
    let room = usize::from(width.saturating_sub(2));
    let help = ("?", "Help");
    let help_width = help.0.width() + 1 + help.1.width();
    // Each left-hand action includes one label space and two trailing spaces.
    let action_width = |(name, label, _): &RankedHint| name.width() + label.width() + 3;
    let mut used = actions.iter().map(action_width).sum::<usize>();
    while used + help_width > room && !actions.is_empty() {
        let index = actions
            .iter()
            .enumerate()
            .max_by_key(|(_, hint)| hint.2)
            .unwrap()
            .0;
        used -= action_width(&actions.remove(index));
    }
    let mut line = Line::from(" ").bg(theme.panel);
    for (name, label, _) in actions {
        line.push_span(key(theme, name));
        line.push_span(" ");
        line.push_span(label.fg(theme.muted));
        line.push_span("  ");
    }
    line.push_span(" ".repeat(room.saturating_sub(used + help_width)));
    line.push_span(key(theme, help.0));
    line.push_span(" ");
    line.push_span(help.1.fg(theme.muted));
    line
}

// Try the full labels, then compact ones, before dropping optional actions.
// The last group (e.g. Esc Close) always gets room first.
pub(super) fn bar(
    theme: &ColorTheme,
    width: u16,
    actions: &[Hint],
    tail: &[Hint],
) -> Line<'static> {
    let room = usize::from(width.saturating_sub(2));
    let description = |label: &str| usize::from(!label.is_empty()) + label.width();
    let group_width = |group: &[Hint]| {
        group
            .iter()
            .map(|(name, label)| name.width() + description(label))
            .sum::<usize>()
            + 2 * group.len().saturating_sub(1)
    };
    let reserved = group_width(tail) + if tail.is_empty() { 0 } else { 3 };
    let compact = width < 80 && group_width(actions) + reserved > room;
    let mut line = Line::from(" ").bg(theme.panel);
    let mut used = 0;
    for (group, reserve, tight) in [
        (actions, reserved, false),
        (tail, 0, group_width(tail) > room),
    ] {
        let mut gap: usize = if used == 0 { 0 } else { 3 };
        for &(name, label) in group {
            let mut shortcut = key(theme, name);
            if compact && let Some(rest) = name.strip_prefix("Ctrl+") {
                shortcut = key(theme, format!("^{rest}"));
            }
            let next = used + gap + shortcut.width() + description(label);
            if next + reserve > room {
                continue;
            }
            if gap > 0 {
                line.push_span(&"   "[..gap]);
            }
            line.push_span(shortcut);
            if !label.is_empty() {
                line.push_span(" ");
                line.push_span(label.fg(theme.text));
            }
            used = next;
            gap = if tight { 1 } else { 2 };
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_preserves_keys_and_mutes_only_the_descriptions() {
        let theme = &ColorTheme::default();
        let line = playback_bar(theme, 24, vec![("Space", "Play", 0), ("q", "Quit", 0)]);
        assert_eq!(line.to_string(), " Space Play      ? Help");
        for span in line.spans {
            match span.content.as_ref() {
                "Space" | "?" => assert_eq!(span.style.fg, Some(theme.secondary)),
                "Play" | "Help" => assert_eq!(span.style.fg, Some(theme.muted)),
                _ => assert!(span.content.trim().is_empty()),
            }
        }
    }

    #[test]
    fn fit_whole_actions_by_terminal_columns() {
        let theme = &ColorTheme::default();
        let actions = [("x", "全é👩‍💻"), ("y", "Next")];
        assert_eq!(bar(theme, 9, &actions, &[]).to_string(), " x 全é👩‍💻");
        assert_eq!(bar(theme, 8, &actions[..1], &[]).to_string(), " ");
        assert_eq!(
            bar(
                theme,
                24,
                &[("Space", "Play"), ("hl", "Step")],
                &[("?", "Help"), ("q", "")]
            )
            .to_string(),
            " Space Play   ? Help  q"
        );
    }
}
