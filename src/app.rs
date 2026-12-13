mod history;

use std::{
    io,
    time::{Duration, Instant},
};

use history::History;
use itsuki::zero_indexed_enum;
use laurier::{key_code, key_code_char};
use ratatui::{
    Terminal,
    backend::Backend,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind},
};
use tui_input::{Input, backend::crossterm::EventHandler};

use crate::{
    event::{self, Clock, Speed},
    interpreter::{Interpreter, RuntimeError, StepEvent},
    ui,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    Running,
    Paused,
    Done,
    Error(RuntimeError),
}

impl State {
    fn initial(interpreter: &Interpreter) -> Self {
        if interpreter.end() {
            Self::Done
        } else {
            Self::Ready
        }
    }
}

#[zero_indexed_enum]
enum EditState {
    None,
    EditInput,
}

#[zero_indexed_enum]
enum SelectItem {
    Source,
    Input,
    Memory,
    Output,
    Reset,
    Start,
    Pause,
    Step,
    Speed,
}

impl SelectItem {
    fn next_in_state(&self, state: State) -> SelectItem {
        let not_allowed = Self::not_allowed_items(state);
        self.next_in(|item| !not_allowed.contains(&item))
    }

    fn prev_in_state(&self, state: State) -> SelectItem {
        let not_allowed = Self::not_allowed_items(state);
        self.prev_in(|item| !not_allowed.contains(&item))
    }

    fn not_allowed_items(state: State) -> &'static [SelectItem] {
        use SelectItem::*;
        match state {
            State::Ready => &[Reset, Pause],
            State::Done | State::Error(_) => &[Start, Pause, Step, Speed],
            State::Paused => &[Pause],
            State::Running => &[Start],
        }
    }
}

pub struct App {
    pub state: State,
    pub edit_state: EditState,
    pub selected: SelectItem,
    pub source_scroll_offset: usize,
    pub input_input: Input,
    pub interpreter: Interpreter,
    history: History,
    pub speed: Speed,
    pub debug: bool,
    quit: bool,
}

impl App {
    pub fn new(interpreter: Interpreter, debug: bool) -> App {
        let input_input = Input::default();

        App {
            state: State::initial(&interpreter),
            edit_state: EditState::None,
            selected: SelectItem::Source,
            source_scroll_offset: 0,
            input_input,
            interpreter,
            history: History::default(),
            speed: Speed::default(),
            debug,
            quit: false,
        }
    }

    pub fn start<B: Backend<Error = io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> io::Result<()> {
        self.run(Instant::now, event::wait, |app| {
            terminal.draw(|frame| ui::render(frame, app))?;
            Ok(())
        })
    }

    fn run(
        &mut self,
        now: impl Fn() -> Instant,
        mut wait: impl FnMut(Option<Duration>) -> io::Result<Option<Event>>,
        mut draw: impl FnMut(&Self) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut clock = Clock::new(now(), 30);
        draw(self)?;
        clock.drawn(now());
        loop {
            let running = self.state == State::Running;
            let speed = self.speed;
            let timeout = running.then(|| clock.timeout(now(), speed));
            let mut redraw = match wait(timeout)? {
                Some(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    self.handle_key_event(key);
                    if self.quit {
                        return Ok(());
                    }
                    true
                }
                Some(Event::Resize(..)) => true,
                _ => false,
            };
            let time = now();
            if running != (self.state == State::Running) || speed != self.speed {
                clock.restart(time);
            }
            if self.state == State::Running && clock.step_due(time, self.speed) {
                self.advance(State::Running);
                redraw |= self.state != State::Running;
            }
            if redraw || clock.frame_due(time) {
                draw(self)?;
                clock.drawn(time);
            }
        }
    }

    fn handle_key_event(&mut self, key: KeyEvent) {
        use ratatui as ratatui_crossterm;

        if self.edit_state == EditState::EditInput {
            match key {
                key_code_char!('c', Ctrl) => {
                    self.quit = true;
                }
                key_code!(KeyCode::Esc) => {
                    self.edit_state = EditState::None;
                    self.reset_interpreter();
                    self.interpreter
                        .set_input(self.input_input.value().as_bytes());
                }
                _ => {
                    self.input_input.handle_event(&Event::Key(key));
                }
            }
            return;
        }

        match key {
            key_code_char!('q') | key_code_char!('c', Ctrl) => self.quit = true,
            key_code!(KeyCode::Esc) => self.pause(),
            key_code_char!(' ') => self.toggle_playback(),
            key_code!(KeyCode::Up) => self.speed.faster(),
            key_code!(KeyCode::Down) => self.speed.slower(),
            key_code!(KeyCode::Right) => self.step_forward(),
            key_code_char!('r') => self.reset(),
            key_code_char!('n', Ctrl) | key_code!(KeyCode::Tab) => {
                self.selected = self.selected.next_in_state(self.state);
            }
            key_code_char!('p', Ctrl) | key_code!(KeyCode::BackTab) => {
                self.selected = self.selected.prev_in_state(self.state);
            }
            key_code_char!('j') => match self.selected {
                SelectItem::Source => {
                    let line_count = self.interpreter.program().lines().len();
                    if self.source_scroll_offset + 1 < line_count {
                        self.source_scroll_offset += 1;
                    }
                }
                SelectItem::Speed => self.speed.faster(),
                _ => {}
            },
            key_code_char!('k') => match self.selected {
                SelectItem::Source => {
                    if self.source_scroll_offset > 0 {
                        self.source_scroll_offset = self.source_scroll_offset.saturating_sub(1);
                    }
                }
                SelectItem::Speed => self.speed.slower(),
                _ => {}
            },
            key_code_char!('e') => {
                if let (State::Ready, SelectItem::Input) = (self.state, self.selected) {
                    self.edit_state = EditState::EditInput;
                }
            }
            key_code!(KeyCode::Enter) => match self.selected {
                SelectItem::Reset => self.reset(),
                SelectItem::Start | SelectItem::Pause => self.toggle_playback(),
                SelectItem::Step => self.step_forward(),
                _ => {}
            },
            _ => {}
        }
    }

    fn pause(&mut self) {
        if self.state == State::Running {
            self.state = State::Paused;
            if self.selected == SelectItem::Pause {
                self.selected = SelectItem::Start;
            }
        }
    }

    fn toggle_playback(&mut self) {
        match self.state {
            State::Running => return self.pause(),
            State::Error(_) => return,
            State::Done => {
                if self.interpreter.total_step_count() == 0 {
                    return;
                }
                self.reset();
            }
            State::Ready | State::Paused => {}
        }
        self.state = State::Running;
        if self.selected == SelectItem::Start {
            self.selected = SelectItem::Pause;
        }
    }

    fn step_forward(&mut self) {
        if matches!(self.state, State::Done | State::Error(_)) {
            return;
        }
        self.pause();
        self.advance(State::Paused);
    }

    fn reset(&mut self) {
        self.reset_interpreter();
        self.selected = if self.state == State::Done {
            SelectItem::Reset
        } else {
            SelectItem::Start
        };
    }

    fn advance(&mut self, active: State) {
        match self.interpreter.step() {
            Ok(Some(event)) => {
                self.history.record(event);
                if !self.interpreter.end() {
                    self.state = active;
                    return;
                }
            }
            Err(err) => {
                self.state = State::Error(err);
                self.selected = SelectItem::Reset;
                return;
            }
            Ok(None) => {}
        }
        self.state = State::Done;
        self.selected = SelectItem::Reset;
    }

    #[cfg_attr(not(test), expect(dead_code))]
    fn step_back(&mut self) -> Result<StepEvent, &'static str> {
        let event = self.history.pop_undo().ok_or_else(|| {
            if self.interpreter.total_step_count() == 0 {
                "At start of program"
            } else {
                "History limit reached"
            }
        })?;
        self.interpreter.undo(event);
        self.state = if self.interpreter.total_step_count() == 0 {
            State::Ready
        } else {
            State::Paused
        };
        if matches!(self.selected, SelectItem::Reset | SelectItem::Pause) {
            self.selected = SelectItem::Step;
        }
        Ok(event)
    }

    fn reset_interpreter(&mut self) {
        self.history.reset();
        self.interpreter.reset();
        self.state = State::initial(&self.interpreter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{interpreter::DEFAULT_CELLS, program::Program};
    use ratatui::backend::TestBackend;

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::render(frame, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    fn test_app(source: &str) -> App {
        let program = Program::parse(source.into()).unwrap();
        let vm = Interpreter::new(program, b"", 1, false).unwrap();
        App::new(vm, false)
    }

    fn press(app: &mut App, key: KeyCode) {
        app.handle_key_event(KeyEvent::from(key));
    }

    #[test]
    fn right_pauses_and_steps_once_then_space_replays_from_done() {
        let mut app = test_app("+.");
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.state, State::Paused);
        assert_eq!(app.interpreter.total_step_count(), 1);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.state, State::Done);
        assert_eq!(app.interpreter.output(), &[1]);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.history.recent().count(), 2);
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(app.state, State::Running);
        assert!(app.interpreter.output().is_empty());
        assert_eq!(app.history.recent().count(), 0);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.state, State::Paused);
        assert!(!app.quit);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.state, State::Ready);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.quit);
    }

    #[test]
    fn empty_program_stays_done() {
        let mut app = test_app("コメント");
        assert_eq!(app.state, State::Done);
        for key in [KeyCode::Char(' '), KeyCode::Right, KeyCode::Char('r')] {
            press(&mut app, key);
            assert_eq!(app.state, State::Done);
            assert_eq!(app.interpreter.total_step_count(), 0);
        }
    }

    #[test]
    fn editing_does_not_trigger_playback_shortcuts() {
        let mut app = test_app(",.");
        for key in [
            KeyCode::Tab,
            KeyCode::Char('e'),
            KeyCode::Char('q'),
            KeyCode::Char(' '),
            KeyCode::Char('r'),
            KeyCode::Right,
            KeyCode::Esc,
        ] {
            press(&mut app, key);
        }
        assert_eq!(app.interpreter.unread_input(), b"q r");
        assert_eq!(app.state, State::Ready);
        assert!(!app.quit);
    }

    #[test]
    fn history_stops_at_the_boundary_and_only_replays_removed_steps() {
        let mut app = test_app("+++.");
        app.history = History::new(2);
        for _ in 0..4 {
            app.advance(State::Paused);
        }
        assert_eq!(app.state, State::Done);
        app.advance(State::Paused);
        let output = app.step_back().unwrap();
        assert!(app.interpreter.output().is_empty());
        assert_eq!(app.state, State::Paused);
        let write = app.step_back().unwrap();
        assert_eq!(app.step_back(), Err("History limit reached"));
        assert_eq!(app.interpreter.total_step_count(), 2);
        assert_eq!(app.interpreter.memory(), &[2]);
        assert_eq!(app.history.recent().count(), 2);
        for event in [write, output] {
            app.advance(State::Paused);
            assert_eq!(app.history.recent().next_back(), Some(&event));
        }
        assert_eq!(app.history.recent().count(), 4);
        assert_eq!(app.interpreter.output(), &[3]);
        app.handle_key_event(KeyEvent::from(KeyCode::Enter));
        assert_eq!(app.step_back(), Err("At start of program"));
        assert_eq!(app.history.recent().next(), None);
    }

    #[test]
    fn undo_after_an_error_only_reverts_the_last_success() {
        let mut app = test_app("+>");
        app.advance(State::Running);
        app.advance(State::Running);
        assert!(matches!(app.state, State::Error(_)));
        assert_eq!(app.history.recent().count(), 1);
        assert_eq!(app.step_back().unwrap().pc_before, 0);
        assert_eq!(app.state, State::Ready);
        assert_eq!(app.interpreter.memory(), &[0]);
        assert_eq!(app.step_back(), Err("At start of program"));

        let mut app = test_app("<");
        app.advance(State::Paused);
        assert_eq!(app.step_back(), Err("At start of program"));
        assert!(matches!(app.state, State::Error(_)));
    }

    #[test]
    fn default_history_keeps_ten_thousand_undos_and_recent_events() {
        let mut app = test_app("+[]");
        for _ in 0..10_100 {
            app.advance(State::Running);
        }
        for _ in 0..10_000 {
            app.step_back().unwrap();
        }
        assert_eq!(app.state, State::Paused);
        assert_eq!(app.step_back(), Err("History limit reached"));
        assert_eq!(app.interpreter.total_step_count(), 100);
        assert_eq!(app.history.recent().count(), 64);
        assert_eq!(app.interpreter.memory(), &[1]);
    }

    #[test]
    fn first_output_disappears_and_returns_once_on_replay() {
        let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
        let vm = Interpreter::new(program, b"", 8, false).unwrap();
        let mut app = App::new(vm, false);
        for _ in 0..714 {
            app.advance(State::Paused);
        }
        let recent = app.history.recent().copied().collect::<Vec<_>>();
        app.advance(State::Paused);
        assert_eq!(app.interpreter.output(), b"t");
        let event = app.step_back().unwrap();
        assert_eq!(app.interpreter.total_step_count(), 714);
        assert_eq!(app.interpreter.current_ptr(), 6);
        assert!(app.interpreter.output().is_empty());
        assert!(app.history.recent().eq(&recent));
        app.advance(State::Paused);
        assert_eq!(app.history.recent().next_back(), Some(&event));
        assert_eq!(app.interpreter.output(), b"t");
    }

    #[test]
    fn sample_displays_current_address_and_output_byte_count() {
        let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
        let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
        let mut app = App::new(vm, false);
        for (step, ptr, output) in [
            (715, 6, "t"),
            (741, 5, "termbf"),
            (959, 6, "termbf - Terminal Brainf*ck visualizer"),
        ] {
            for _ in app.interpreter.total_step_count()..step {
                app.advance(State::Paused);
            }
            for (width, height) in [(80, 24), (120, 40)] {
                let view = screen(&app, width, height);
                assert!(view.contains(&format!("Memory @{ptr} (30000 cells)")));
                assert!(view.contains(&format!("Output ({} B)", output.len())));
                assert!(view.contains(&format!("│ {output} ")));
            }
        }
        assert_eq!(app.state, State::Done);
    }

    #[test]
    fn edited_utf8_input_survives_reset_and_replay() {
        let program = Program::parse(",.,.,.".into()).unwrap();
        let vm = Interpreter::new(program, b"", 1, true).unwrap();
        let mut app = App::new(vm, false);
        for key in [
            KeyCode::Tab,
            KeyCode::Char('e'),
            KeyCode::Char('あ'),
            KeyCode::Esc,
        ] {
            app.handle_key_event(KeyEvent::from(key));
        }
        for _ in 0..2 {
            app.handle_key_event(KeyEvent::from(KeyCode::Char(' ')));
            app.advance(State::Running);
            app.advance(State::Running);
            let view = screen(&app, 80, 24);
            assert!(view.contains(r"\x81\x82"));
            assert!(view.contains(r"\xE3"));
            for _ in 0..4 {
                app.advance(State::Running);
            }
            assert_eq!(app.interpreter.output(), "あ".as_bytes());
            assert_eq!(app.history.recent().count(), 6);
            app.step_back().unwrap();
            assert_eq!(app.interpreter.output(), &[0xe3, 0x81]);
            app.step_back().unwrap();
            assert_eq!(app.interpreter.unread_input(), &[0x82]);
            app.advance(State::Paused);
            app.advance(State::Paused);
            assert_eq!(app.interpreter.output(), "あ".as_bytes());
            assert_eq!(app.state, State::Done);
            app.handle_key_event(KeyEvent::from(KeyCode::Enter));
            assert_eq!(app.history.recent().next(), None);
            assert_eq!(app.interpreter.unread_input(), "あ".as_bytes());
            assert!(app.interpreter.output().is_empty());
        }
    }

    #[test]
    fn manual_and_auto_errors_stop_at_the_same_instruction_until_reset() {
        for auto in [false, true] {
            let program = Program::parse("+\nあ>".into()).unwrap();
            let vm = Interpreter::new(program, b"", 1, false).unwrap();
            let mut app = App::new(vm, false);
            let enter = KeyEvent::from(KeyCode::Enter);
            if auto {
                app.handle_key_event(KeyEvent::from(KeyCode::Char(' ')));
                app.advance(State::Running);
                app.advance(State::Running);
            } else {
                app.selected = SelectItem::Step;
                app.handle_key_event(enter);
                app.handle_key_event(enter);
            }
            assert!(matches!(app.state, State::Error(_)));
            assert_eq!(app.selected, SelectItem::Reset);
            assert_eq!(app.interpreter.total_step_count(), 1);
            assert_eq!(app.interpreter.memory(), &[1]);
            assert!(screen(&app, 80, 24).contains("ERROR 2:2: past right end of tape"));
            app.handle_key_event(enter);
            assert_eq!(app.state, State::Ready);
            assert_eq!(app.interpreter.memory(), &[0]);
            assert_eq!(app.interpreter.total_step_count(), 0);
        }
    }
}
