use super::*;

pub(super) type Hint = (&'static str, &'static str);

pub(super) fn key(text: impl Into<std::borrow::Cow<'static, str>>) -> Span<'static> {
    Span::raw(text).fg(glow::GOLD).bold()
}

// Try the full labels, then compact ones, before dropping optional actions.
// The last group (e.g. Help and Quit) always gets room first.
pub(super) fn bar(width: u16, actions: &[Hint], tail: &[Hint]) -> Line<'static> {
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
    let mut line = Line::from(" ").bg(PANEL);
    let mut used = 0;
    for (group, reserve, tight) in [
        (actions, reserved, false),
        (tail, 0, group_width(tail) > room),
    ] {
        let mut gap: usize = if used == 0 { 0 } else { 3 };
        for &(name, label) in group {
            let mut shortcut = key(name);
            if compact && let Some(rest) = name.strip_prefix("Ctrl+") {
                shortcut = key(format!("^{rest}"));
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
                line.push_span(label.white());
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
    fn fit_whole_actions_by_terminal_columns() {
        let actions = [("x", "全é👩‍💻"), ("y", "Next")];
        assert_eq!(bar(9, &actions, &[]).to_string(), " x 全é👩‍💻");
        assert_eq!(bar(8, &actions[..1], &[]).to_string(), " ");
        assert_eq!(
            bar(
                24,
                &[("Space", "Play"), ("←→", "Step")],
                &[("?", "Help"), ("q", "")]
            )
            .to_string(),
            " Space Play   ? Help  q"
        );
    }
}
