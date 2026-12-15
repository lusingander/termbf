use std::cell::Cell;

use super::*;

fn key(code: KeyCode) -> Option<Event> {
    Some(Event::Key(KeyEvent::from(code)))
}

fn script(
    app: &mut App,
    inputs: impl IntoIterator<Item = (u64, Option<Event>)>,
) -> (Vec<Option<Duration>>, Vec<(State, usize)>) {
    let time = Cell::new(Instant::now());
    let mut inputs = inputs.into_iter();
    let mut waits = Vec::new();
    let mut frames = Vec::new();
    app.run(
        30,
        || time.get(),
        |timeout| {
            waits.push(timeout);
            let (elapsed, event) = inputs.next().expect("unexpected wait");
            time.set(time.get() + Duration::from_micros(elapsed));
            Ok(event)
        },
        |app| {
            frames.push((app.state, app.interpreter.total_step_count()));
            Ok(())
        },
    )
    .unwrap();
    assert!(inputs.next().is_none());
    (waits, frames)
}

#[test]
fn input_preempts_due_loop_steps_and_paused_time_is_not_replayed() {
    let mut app = test_app("+[]");
    let space = || key(KeyCode::Char(' '));
    let (waits, frames) = script(
        &mut app,
        [
            (0, space()),
            (62_500, None),
            (62_500, None),
            (62_500, None),
            (62_500, space()),
            (60_000_000, Some(Event::Resize(80, 24))),
            (60_000_000, space()),
            (62_500, key(KeyCode::Right)),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    let frame = Some(Duration::from_secs(1) / 30);
    assert_eq!(
        waits,
        [None, frame, frame, frame, frame, frame, None, frame, frame]
    );
    assert_eq!(
        frames,
        [
            (State::Ready, 0),
            (State::Running, 0),
            (State::Running, 1),
            (State::Running, 2),
            (State::Running, 3),
            (State::Paused, 3),
            (State::Paused, 3),
            (State::Running, 3),
            (State::Paused, 4),
        ]
    );
}

#[test]
fn speed_changes_rebase_time_and_completion_bypasses_the_frame_limit() {
    let mut app = test_app("+++.");
    let (waits, frames) = script(
        &mut app,
        [
            (0, key(KeyCode::Char(' '))),
            (60_000, key(KeyCode::Up)),
            (20_000, key(KeyCode::Up)),
            (6_250, None),
            (6_250, None),
            (6_250, None),
            (6_250, None),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    assert_eq!(waits[3..7], [Some(Duration::from_micros(6250)); 4]);
    assert_eq!(waits.last(), Some(&Some(Duration::from_secs(1) / 30)));
    assert_eq!(frames.len(), 5);
    assert_eq!(frames.last(), Some(&(State::Done, 4)));
    assert_eq!(app.interpreter.output(), &[3]);
    assert_eq!(app.history.recent().count(), 4);
}

#[test]
fn speed_clamps_at_both_ends_and_survives_reset() {
    let mut app = test_app("++");
    for expected in [48, 160, 160] {
        press(&mut app, KeyCode::Up);
        assert_eq!(app.speed.rate(), expected);
    }
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.speed.rate(), 160);
    for expected in [48, 16, 4, 4] {
        press(&mut app, KeyCode::Down);
        assert_eq!(app.speed.rate(), expected);
    }
}

#[test]
fn idle_wait_has_no_deadline_and_release_does_not_redraw() {
    let mut app = test_app("");
    let mut release = KeyEvent::from(KeyCode::Char('q'));
    release.kind = KeyEventKind::Release;
    let (waits, frames) = script(
        &mut app,
        [
            (5_000_000, Some(Event::Key(release))),
            (5_000_000, key(KeyCode::Char('q'))),
        ],
    );
    assert_eq!(waits, [None, None]);
    assert_eq!(frames, [(State::Done, 0)]);
}

#[test]
fn input_and_draw_errors_leave_the_loop() {
    let mut app = test_app("+");
    let err = app
        .run(
            30,
            Instant::now,
            |_| Err(io::Error::other("input")),
            |_| Ok(()),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "input");
    let err = app
        .run(
            30,
            Instant::now,
            |_| unreachable!(),
            |_| Err(io::Error::other("draw")),
        )
        .unwrap_err();
    assert_eq!(err.to_string(), "draw");
}

#[test]
fn tiny_terminal_blocks_playback_until_explicit_resume() {
    let mut app = test_app("+[]");
    app.resize(Size::new(0, 0));
    let space = || key(KeyCode::Char(' '));
    let (waits, frames) = script(
        &mut app,
        [
            (0, space()),
            (0, Some(Event::Resize(80, 24))),
            (0, space()),
            (62_500, None),
            (62_500, Some(Event::Resize(3, 1))),
            (0, key(KeyCode::Right)),
            (0, Some(Event::Resize(120, 40))),
            (0, space()),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    assert_eq!(frames[1], (State::Ready, 0));
    assert_eq!(&frames[5..8], &[(State::Paused, 1); 3]);
    assert_eq!(&waits[5..8], &[None; 3]);
    assert_eq!(app.state, State::Running);
    assert_eq!(app.interpreter.total_step_count(), 1);
}

#[test]
fn a_final_step_redraws_until_the_glow_fades_then_waits_for_input() {
    let mut app = test_app("+");
    let (waits, frames) = script(
        &mut app,
        [
            (0, key(KeyCode::Right)),
            (34_000, None),
            (150_000, None),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    let frame = Some(Duration::from_secs(1) / 30);
    assert_eq!(waits, [None, frame, frame, None]);
    assert_eq!(frames[1..], [(State::Done, 1); 3]);
    assert_eq!(app.motion.iter().count(), 0);
}

#[test]
fn disabling_motion_cancels_deadlines_and_preserves_steps() {
    let mut app = test_app("++.");
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('a'));
    assert!(app.motion.enabled() && app.motion.active());
    app.motion.set_enabled(false);
    assert!(!app.motion.active());
    let (waits, _) = script(
        &mut app,
        [
            (0, key(KeyCode::Right)),
            (0, key(KeyCode::Right)),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    assert_eq!(waits, [None; 3]);
    assert_eq!(app.interpreter.output(), &[2]);
    app.reset();
    assert!(!app.motion.enabled());
    press(&mut app, KeyCode::Char('i'));
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.editor.as_ref().unwrap().text, "a");
    assert!(!app.motion.enabled());
}

#[test]
fn fast_frames_keep_each_visited_cell_and_coalesce_repeated_activity() {
    for (rate, increases) in [(48, 1), (160, 2)] {
        let program = Program::parse(">>><++..".into()).unwrap();
        let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
        let mut app = App::new(vm, false);
        for _ in 0..increases {
            app.speed.faster();
        }
        assert_eq!(app.speed.rate(), rate);
        for _ in 0..8 {
            app.motion.elapse(Duration::from_secs(1) / rate as u32);
            app.advance(State::Running);
        }
        assert_eq!(app.interpreter.output(), &[2, 2]);
        assert_eq!(app.recent().count(), 8);
        let cells: Vec<_> = app
            .motion
            .iter()
            .filter(|p| p.event.change == Change::Move)
            .map(|p| p.event.ptr_after)
            .collect();
        assert_eq!(cells, [1, 3, 2]);
        assert_eq!(app.motion.iter().count(), 5);
        assert!(app.motion.iter().all(|p| p.age.is_zero()));
        app.motion.drawn();
        app.motion.elapse(Duration::from_millis(80));
        assert!(!app.motion.iter().any(|p| p.event.change == Change::Move));
    }
}

#[test]
fn replay_has_the_same_result_at_every_rate_with_or_without_motion() {
    let source = std::fs::read_to_string("bf/termbf.bf").unwrap();
    let mut expected = None;
    for fps in [30, 60] {
        for (rate, increases) in [(4, 0), (16, 0), (48, 1), (160, 2)] {
            for enabled in [false, true] {
                let vm = Interpreter::new(Program::parse(source.clone()).unwrap(), b"", 8, false)
                    .unwrap();
                let mut app = App::new(vm, false);
                if !enabled {
                    app.motion.set_enabled(false);
                }
                if rate == 4 {
                    app.speed.slower();
                }
                for _ in 0..increases {
                    app.speed.faster();
                }
                assert_eq!(app.speed.rate(), rate);
                let start = Instant::now();
                let now = Cell::new(start);
                let mut started = false;
                let mut done = None;
                app.run(
                    fps,
                    || now.get(),
                    |timeout| {
                        if !started {
                            started = true;
                            return Ok(key(KeyCode::Char(' ')));
                        }
                        let Some(wait) = timeout else {
                            return Ok(key(KeyCode::Char('q')));
                        };
                        assert!(!wait.is_zero());
                        now.set(now.get() + wait);
                        assert!(now.get() - start < Duration::from_secs(241));
                        Ok(None)
                    },
                    |app| {
                        if app.state == State::Done {
                            done.get_or_insert(now.get() - start);
                        }
                        Ok(())
                    },
                )
                .unwrap();
                assert_eq!(
                    done,
                    Some(Duration::from_nanos(959_000_000_000_u64.div_ceil(rate)))
                );
                assert!(!app.motion.active());
                let vm = &app.interpreter;
                assert_eq!(vm.total_step_count(), 959);
                assert_eq!(vm.output(), b"termbf - Terminal Brainf*ck visualizer");
                let result = (
                    vm.memory().to_vec(),
                    vm.current_ptr(),
                    app.recent().copied().collect::<Vec<_>>(),
                );
                assert_eq!(expected.get_or_insert_with(|| result.clone()), &result);
            }
        }
    }
}

#[test]
fn left_pauses_and_undoes_one_step_even_when_another_is_due() {
    let mut app = test_app("+[]");
    let (_, frames) = script(
        &mut app,
        [
            (0, key(KeyCode::Char(' '))),
            (62_500, None),
            (62_500, None),
            (62_500, key(KeyCode::Left)),
            (0, key(KeyCode::Char('q'))),
        ],
    );
    assert_eq!(frames.last(), Some(&(State::Paused, 1)));
}

#[test]
fn view_changes_preserve_playback_deadlines_and_survive_reset() {
    for (speed, interval) in [(KeyCode::Down, 250_000), (KeyCode::Up, 6_250)] {
        let mut app = test_app(",.[-]");
        app.interpreter.set_input(b"A");
        press(&mut app, speed);
        press(&mut app, speed);
        let (_, frames) = script(
            &mut app,
            [
                (0, key(KeyCode::Char(' '))),
                (interval, key(KeyCode::Char('m'))),
                (interval, key(KeyCode::Char('v'))),
                (interval / 2, key(KeyCode::Char('f'))),
                (interval / 2, key(KeyCode::Esc)),
                (0, key(KeyCode::Char('q'))),
            ],
        );
        assert_eq!(
            &frames[2..],
            &[
                (State::Running, 1),
                (State::Running, 2),
                (State::Running, 2),
                (State::Running, 3)
            ]
        );
        assert_eq!(app.interpreter.input_pos(), 1);
        assert_eq!(app.interpreter.output(), b"A");
        assert_eq!(app.recent().count(), 3);
        assert!(!app.focus);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.view, View::Bits);
        assert_eq!(app.value_format, ValueFormat::Decimal);
    }
}

#[test]
fn paste_is_a_single_edit_and_cannot_answer_the_menu_or_run_commands() {
    let mut app = test_app(",.");
    let paste = || Some(Event::Paste("q ?mi\r\nあ\re\u{301}".into()));
    let ctrl = |ch| {
        Some(Event::Key(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::CONTROL,
        )))
    };
    let mut inputs = [
        paste(),
        key(KeyCode::Char('i')),
        paste(),
        ctrl('z'),
        ctrl('y'),
        key(KeyCode::Esc),
        Some(Event::Paste("d".into())),
        key(KeyCode::Char('a')),
        key(KeyCode::Char('q')),
    ]
    .into_iter();
    let mut drafts = Vec::new();
    let now = Instant::now();
    app.run(
        30,
        || now,
        |_| Ok(inputs.next().expect("unexpected wait")),
        |app| {
            if let Some(draft) = &app.editor {
                drafts.push(draft.text.clone());
            }
            Ok(())
        },
    )
    .unwrap();
    assert!(inputs.next().is_none());
    let text = "q ?mi\nあ\ne\u{301}";
    drafts.dedup();
    assert_eq!(drafts, ["", text, "", text]);
    assert_eq!(app.interpreter.input(), text.as_bytes());
    assert_eq!(app.state, State::Ready);
    assert_eq!(app.view, View::Trace);
}
