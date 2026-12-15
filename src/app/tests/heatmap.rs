use super::*;

fn heatmap_app(source: &str, cells: usize) -> App {
    let program = Program::parse(source.into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", cells, false).unwrap(), false);
    app.view = View::Heatmap;
    app
}

#[test]
fn heatmap_fades_departures_without_altering_visit_counts_or_density() {
    let mut app = heatmap_app("+>", 16);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let start = playback_frame(&app);
    assert_eq!(start[(2, 9)].symbol(), "░");
    assert_ne!(start[(2, 9)].bg, app.theme.background);
    assert_eq!(start[(7, 9)].symbol(), "◆");
    assert_eq!(start[(7, 9)].fg, app.theme.flash);
    assert_ne!(start[(7, 9)].bg, start[(5, 5)].bg);
    assert_eq!(start[(12, 9)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(150));
    let fading = playback_frame(&app);
    assert_eq!(fading[(7, 9)].fg, app.theme.active);
    assert_ne!(fading[(2, 9)].bg, start[(2, 9)].bg);
    assert_ne!(fading[(2, 9)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(170));
    let settled = playback_frame(&app);
    assert_eq!(settled[(2, 9)].bg, app.theme.background);
    assert_eq!(settled[(7, 9)].bg, app.theme.background);
    for y in 4..13 {
        for x in 0..80 {
            assert_eq!(start[(x, y)].symbol(), settled[(x, y)].symbol());
        }
    }
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
}

#[test]
fn heatmap_relights_a_shared_bin_without_leaving_a_trail_inside_it() {
    let mut app = heatmap_app("+>+", DEFAULT_CELLS);
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app)[(0, 5)].fg, app.theme.flash);
    press(&mut app, KeyCode::Right);
    let repeated = playback_frame(&app);
    assert_eq!(repeated[(0, 5)].symbol(), "◆");
    assert_ne!(repeated[(0, 5)].fg, app.theme.active);
    assert_ne!(repeated[(0, 5)].fg, app.theme.flash);
    assert_eq!(repeated[(1, 5)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(120));
    let quiet = playback_frame(&app);
    assert_eq!(quiet[(0, 5)].bg, app.theme.background);
    assert_eq!(quiet[(0, 5)].fg, app.theme.active);
    press(&mut app, KeyCode::Right);
    assert_eq!(playback_frame(&app)[(0, 5)], repeated[(0, 5)]);
    assert!(screen(&app, 80, 24).contains("◆3 hits"));
}

#[test]
fn heatmap_shows_activity_on_solid_blocks_and_limits_fast_flashes() {
    let mut app = heatmap_app(&"+".repeat(66), 16);
    app.speed.faster();
    app.speed.faster();
    for _ in 0..66 {
        app.advance(State::Running);
    }
    app.motion.elapse(Duration::from_millis(100));
    let lit = playback_frame(&app);
    assert_eq!(lit[(3, 9)].symbol(), "█");
    assert_ne!(lit[(3, 9)].fg, app.theme.accent);
    assert_ne!(lit[(2, 9)].fg, app.theme.flash);
    assert_ne!(lit[(2, 9)].fg, app.theme.active);
    assert!(screen(&app, 80, 24).contains("◆64 hits"));
    app.motion.drawn();
    app.motion.elapse(Duration::from_millis(100));
    let settled = playback_frame(&app);
    assert_eq!(settled[(3, 9)].fg, app.theme.accent);
    assert_eq!(settled[(2, 9)].fg, app.theme.active);
}

#[test]
fn heatmap_rewind_returns_light_across_rows_without_restoring_the_undone_visit() {
    let mut app = heatmap_app(&">".repeat(80), 640);
    for _ in 0..80 {
        press(&mut app, KeyCode::Right);
    }
    press(&mut app, KeyCode::Left);
    let start = playback_frame(&app);
    assert_eq!(start[(79, 5)].symbol(), "◆");
    assert_eq!(start[(79, 5)].fg, app.theme.active);
    assert_eq!(start[(0, 6)].symbol(), "·");
    assert_ne!(start[(0, 6)].bg, app.theme.background);
    assert_eq!(start[(78, 5)].bg, app.theme.background);
    app.motion.elapse(Duration::from_millis(100));
    let arrival = playback_frame(&app);
    assert_eq!(arrival[(79, 5)].fg, app.theme.flash);
    assert_eq!(arrival[(0, 6)].bg, app.theme.background);
    press(&mut app, KeyCode::Right);
    let replay = playback_frame(&app);
    assert_eq!(replay[(0, 6)].symbol(), "◆");
    assert_eq!(replay[(0, 6)].fg, app.theme.flash);
    assert!(app.motion.rewind().is_none());
}

#[test]
fn heatmap_rewind_inside_one_bin_preserves_the_marker_and_settles() {
    let mut app = heatmap_app("+>", DEFAULT_CELLS);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    app.motion.elapse(Duration::from_millis(100));
    let arrival = playback_frame(&app);
    assert_eq!(arrival[(0, 5)].symbol(), "◆");
    assert_ne!(arrival[(0, 5)].fg, app.theme.active);
    assert_ne!(arrival[(0, 5)].fg, app.theme.flash);
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
    app.motion.elapse(Duration::from_millis(100));
    let settled = playback_frame(&app);
    assert_eq!(settled[(0, 5)].fg, app.theme.active);
    app.motion.set_enabled(false);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Left);
    assert_eq!(playback_frame(&app), settled);
}

#[test]
fn heatmap_labels_the_current_address_range_only_when_it_fits() {
    let mut app = heatmap_app(&">".repeat(47), DEFAULT_CELLS);
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 0-46"));
    for _ in 0..47 {
        press(&mut app, KeyCode::Right);
    }
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 47-93"));
    assert!(screen(&app, 80, 24).contains("◆1 hit"));
    press(&mut app, KeyCode::Left);
    assert!(screen(&app, 80, 24).contains("HEATMAP  Bin 0-46"));
    let narrow = screen(&app, 60, 18);
    assert!(!narrow.contains("  Bin "));
    assert!(narrow.contains("HEATMAP"));
    assert!(narrow.contains("cells/bin ◆46 hits"));
    assert!(screen(&app, 48, 18).contains("125 cells/bin  Bin 0-124"));
    assert!(!screen(&app, 24, 18).contains("  Bin "));
    assert!(!screen(&heatmap_app("+", 16), 80, 24).contains("  Bin "));
}

#[test]
fn heatmap_tracks_destinations_through_rewind_resize_and_reset() {
    let program = Program::parse("+>>+<".into()).unwrap();
    let mut app = App::new(Interpreter::new(program, b"", 3, false).unwrap(), false);
    app.view = View::Heatmap;
    for _ in 0..5 {
        press(&mut app, KeyCode::Right);
    }
    let done = screen(&app, 80, 24);
    assert!(done.contains("5 steps 0-2 1 cell/bin ◆2 hits"));
    assert_eq!(done.matches('◆').count(), 2);
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    let rewound = screen(&app, 80, 24);
    assert!(rewound.contains("3 steps 0-2 1 cell/bin ◆1 hit"));
    assert!(!rewound.contains('▒'));
    press(&mut app, KeyCode::Char('f'));
    app.resize(Size::new(24, 18));
    let compact = screen(&app, 24, 18);
    assert!(compact.contains("3 steps 0-2 ◆1"));
    assert!(compact.contains("1 cell/bin"));
    press(&mut app, KeyCode::Char('r'));
    assert!(screen(&app, 24, 18).contains("0 steps 0-2 ◆0"));
}
