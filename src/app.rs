mod history;

use std::{
    sync::{Arc, RwLock, mpsc},
    time::Duration,
};

use history::History;
use itsuki::zero_indexed_enum;
use laurier::{key_code, key_code_char};
use ratatui::{
    Terminal,
    backend::Backend,
    crossterm::event::{Event, KeyCode, KeyEvent},
};
use tui_input::{Input, backend::crossterm::EventHandler};

use crate::{
    event::AppEvent,
    interpreter::{Interpreter, RuntimeError, StepEvent},
    ui,
};

#[zero_indexed_enum]
enum State {
    Default,
    Stop,
    Play,
    AutoPlay,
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
            State::Default => &[Reset, Pause],
            State::Stop => &[Start, Pause, Step, Speed],
            State::Play => &[Pause],
            State::AutoPlay => &[Start],
        }
    }
}

#[zero_indexed_enum]
enum Speed {
    VerySlow,
    Slow,
    Normal,
    Fast,
    VeryFast,
}

impl Speed {
    pub fn sleep_duration(&self) -> Duration {
        match self {
            Speed::VerySlow => Duration::from_millis(500),
            Speed::Slow => Duration::from_millis(200),
            Speed::Normal => Duration::from_millis(100),
            Speed::Fast => Duration::from_millis(50),
            Speed::VeryFast => Duration::from_millis(20),
        }
    }
}

pub struct App {
    pub state: State,
    pub edit_state: EditState,
    pub selected: SelectItem,
    pub source_scroll_offset: usize,
    pub input_input: Input,
    pub error: Option<RuntimeError>,
    pub interpreter: Interpreter,
    history: History,
    pub speed: Arc<RwLock<Speed>>,
    pub debug: bool,
    quit: bool,
}

impl App {
    pub fn new(interpreter: Interpreter, speed: Arc<RwLock<Speed>>, debug: bool) -> App {
        let input_input = Input::default();

        App {
            state: State::Default,
            edit_state: EditState::None,
            selected: SelectItem::Source,
            source_scroll_offset: 0,
            input_input,
            error: None,
            interpreter,
            history: History::default(),
            speed,
            debug,
            quit: false,
        }
    }

    pub fn start<B: Backend>(
        &mut self,
        terminal: &mut Terminal<B>,
        rx: mpsc::Receiver<AppEvent>,
    ) -> Result<(), B::Error> {
        while !self.quit {
            terminal.draw(|f| ui::render(f, self))?;

            match rx.recv().unwrap() {
                AppEvent::Key(key) => {
                    self.handle_key_event(key);
                }
                AppEvent::Resize(w, h) => {
                    self.handle_resize(w, h);
                }
                AppEvent::Tick => {
                    self.handle_tick();
                }
            }
        }
        Ok(())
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
            key_code!(KeyCode::Esc) | key_code_char!('c', Ctrl) => {
                self.quit = true;
            }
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
                SelectItem::Speed => {
                    let mut s = self.speed.write().unwrap();
                    *s = s.next();
                }
                _ => {}
            },
            key_code_char!('k') => match self.selected {
                SelectItem::Source => {
                    if self.source_scroll_offset > 0 {
                        self.source_scroll_offset = self.source_scroll_offset.saturating_sub(1);
                    }
                }
                SelectItem::Speed => {
                    let mut s = self.speed.write().unwrap();
                    *s = s.prev();
                }
                _ => {}
            },
            key_code_char!('e') => {
                if let (State::Default, SelectItem::Input) = (self.state, self.selected) {
                    self.edit_state = EditState::EditInput;
                }
            }
            key_code!(KeyCode::Enter) => match self.selected {
                SelectItem::Reset => {
                    self.state = State::Default;
                    self.selected = SelectItem::Start;
                    self.reset_interpreter();
                }
                SelectItem::Start => {
                    if !self.interpreter.end() {
                        self.state = State::AutoPlay;
                        self.selected = SelectItem::Pause;
                    }
                }
                SelectItem::Pause => {
                    if !self.interpreter.end() {
                        self.state = State::Play;
                        self.selected = SelectItem::Start;
                    }
                }
                SelectItem::Step => self.advance(State::Play),
                _ => {}
            },
            key_code_char!(' ') => {
                match self.state {
                    State::Default | State::Play => {
                        self.state = State::AutoPlay;
                    }
                    State::AutoPlay => {
                        self.state = State::Play;
                    }
                    _ => {}
                }
                match self.selected {
                    SelectItem::Start => {
                        self.selected = SelectItem::Pause;
                    }
                    SelectItem::Pause => {
                        self.selected = SelectItem::Start;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn handle_resize(&mut self, _w: u16, _h: u16) {}

    fn handle_tick(&mut self) {
        if self.state == State::AutoPlay {
            self.advance(State::AutoPlay);
        }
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
            Err(err) => self.error = Some(err),
            Ok(None) => {}
        }
        self.state = State::Stop;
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
        self.error = None;
        self.state = if self.interpreter.total_step_count() == 0 {
            State::Default
        } else {
            State::Play
        };
        if matches!(self.selected, SelectItem::Reset | SelectItem::Pause) {
            self.selected = SelectItem::Step;
        }
        Ok(event)
    }

    fn reset_interpreter(&mut self) {
        self.history.reset();
        self.error = None;
        self.interpreter.reset();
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
        App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false)
    }

    #[test]
    fn history_stops_at_the_boundary_and_only_replays_removed_steps() {
        let mut app = test_app("+++.");
        app.history = History::new(2);
        for _ in 0..4 {
            app.advance(State::Play);
        }
        assert_eq!(app.state, State::Stop);
        app.advance(State::Play);
        let output = app.step_back().unwrap();
        assert!(app.interpreter.output().is_empty());
        assert_eq!(app.state, State::Play);
        let write = app.step_back().unwrap();
        assert_eq!(app.step_back(), Err("History limit reached"));
        assert_eq!(app.interpreter.total_step_count(), 2);
        assert_eq!(app.interpreter.memory(), &[2]);
        assert_eq!(app.history.recent().count(), 2);
        for event in [write, output] {
            app.advance(State::Play);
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
        app.advance(State::AutoPlay);
        app.handle_tick();
        assert!(app.error.is_some());
        assert_eq!(app.history.recent().count(), 1);
        assert_eq!(app.step_back().unwrap().pc_before, 0);
        assert!(app.error.is_none());
        assert_eq!(app.state, State::Default);
        assert_eq!(app.interpreter.memory(), &[0]);
        assert_eq!(app.step_back(), Err("At start of program"));

        let mut app = test_app("<");
        app.advance(State::Play);
        assert_eq!(app.step_back(), Err("At start of program"));
        assert!(app.error.is_some());
        assert_eq!(app.state, State::Stop);
    }

    #[test]
    fn default_history_keeps_ten_thousand_undos_and_recent_events() {
        let mut app = test_app("+[]");
        for _ in 0..10_100 {
            app.advance(State::AutoPlay);
        }
        for _ in 0..10_000 {
            app.step_back().unwrap();
        }
        assert_eq!(app.state, State::Play);
        assert_eq!(app.step_back(), Err("History limit reached"));
        assert_eq!(app.interpreter.total_step_count(), 100);
        assert_eq!(app.history.recent().count(), 64);
        assert_eq!(app.interpreter.memory(), &[1]);
    }

    #[test]
    fn first_output_disappears_and_returns_once_on_replay() {
        let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
        let vm = Interpreter::new(program, b"", 8, false).unwrap();
        let mut app = App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false);
        for _ in 0..714 {
            app.advance(State::Play);
        }
        let recent = app.history.recent().copied().collect::<Vec<_>>();
        app.advance(State::Play);
        assert_eq!(app.interpreter.output(), b"t");
        let event = app.step_back().unwrap();
        assert_eq!(app.interpreter.total_step_count(), 714);
        assert_eq!(app.interpreter.current_ptr(), 6);
        assert!(app.interpreter.output().is_empty());
        assert!(app.history.recent().eq(&recent));
        app.advance(State::Play);
        assert_eq!(app.history.recent().next_back(), Some(&event));
        assert_eq!(app.interpreter.output(), b"t");
    }

    #[test]
    fn sample_displays_current_address_and_output_byte_count() {
        let program = Program::parse(std::fs::read_to_string("bf/termbf.bf").unwrap()).unwrap();
        let vm = Interpreter::new(program, b"", DEFAULT_CELLS, false).unwrap();
        let mut app = App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false);
        for (step, ptr, output) in [
            (715, 6, "t"),
            (741, 5, "termbf"),
            (959, 6, "termbf - Terminal Brainf*ck visualizer"),
        ] {
            for _ in app.interpreter.total_step_count()..step {
                app.advance(State::Play);
            }
            for (width, height) in [(80, 24), (120, 40)] {
                let view = screen(&app, width, height);
                assert!(view.contains(&format!("Memory @{ptr} (30000 cells)")));
                assert!(view.contains(&format!("Output ({} B)", output.len())));
                assert!(view.contains(&format!("│ {output} ")));
            }
        }
        assert_eq!(app.state, State::Stop);
        assert!(app.error.is_none());
    }

    #[test]
    fn edited_utf8_input_survives_reset_and_replay() {
        let program = Program::parse(",.,.,.".into()).unwrap();
        let vm = Interpreter::new(program, b"", 1, true).unwrap();
        let mut app = App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false);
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
            app.handle_tick();
            app.handle_tick();
            let view = screen(&app, 80, 24);
            assert!(view.contains(r"\x81\x82"));
            assert!(view.contains(r"\xE3"));
            for _ in 0..4 {
                app.handle_tick();
            }
            assert_eq!(app.interpreter.output(), "あ".as_bytes());
            assert_eq!(app.history.recent().count(), 6);
            app.step_back().unwrap();
            assert_eq!(app.interpreter.output(), &[0xe3, 0x81]);
            app.step_back().unwrap();
            assert_eq!(app.interpreter.unread_input(), &[0x82]);
            app.advance(State::Play);
            app.advance(State::Play);
            assert_eq!(app.interpreter.output(), "あ".as_bytes());
            assert_eq!(app.state, State::Stop);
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
            let mut app = App::new(vm, Arc::new(RwLock::new(Speed::Normal)), false);
            let enter = KeyEvent::from(KeyCode::Enter);
            if auto {
                app.handle_key_event(KeyEvent::from(KeyCode::Char(' ')));
                app.handle_tick();
                app.handle_tick();
            } else {
                app.selected = SelectItem::Step;
                app.handle_key_event(enter);
                app.handle_key_event(enter);
            }
            app.handle_tick();
            assert_eq!(
                app.error.as_ref().unwrap().to_string(),
                "2:2: past right end of tape"
            );
            assert_eq!(app.state, State::Stop);
            assert_eq!(app.selected, SelectItem::Reset);
            assert_eq!(app.interpreter.total_step_count(), 1);
            assert_eq!(app.interpreter.memory(), &[1]);
            assert!(screen(&app, 80, 24).contains("ERROR 2:2: past right end of tape"));
            app.handle_key_event(enter);
            assert!(app.error.is_none());
            assert_eq!(app.interpreter.memory(), &[0]);
            assert_eq!(app.interpreter.total_step_count(), 0);
        }
    }
}
