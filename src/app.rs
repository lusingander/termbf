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
    layout::Size,
};
use tui_input::{Input, backend::crossterm::EventHandler};

use crate::{
    event::{self, Clock, Speed},
    interpreter::{Interpreter, RuntimeError, StepEvent},
    ui,
    widget::memory::TapeWindow,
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
    pub input_input: Input,
    pub interpreter: Interpreter,
    history: History,
    pub speed: Speed,
    pub debug: bool,
    size: Size,
    tape_base: usize,
    quit: bool,
}

impl App {
    pub fn new(interpreter: Interpreter, debug: bool) -> App {
        let input_input = Input::default();

        App {
            state: State::initial(&interpreter),
            edit_state: EditState::None,
            selected: SelectItem::Source,
            input_input,
            interpreter,
            history: History::default(),
            speed: Speed::default(),
            debug,
            tape_base: 0,
            size: Size::new(80, 24),
            quit: false,
        }
    }

    pub fn recent(&self) -> impl Iterator<Item = &StepEvent> {
        self.history.recent().rev()
    }

    pub fn start<B: Backend<Error = io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> io::Result<()> {
        self.resize(terminal.size()?);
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
                Some(Event::Resize(width, height)) => {
                    self.resize(Size::new(width, height));
                    true
                }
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

    pub fn tape_window(&self, width: u16) -> TapeWindow {
        TapeWindow::follow(
            self.tape_base,
            self.interpreter.current_ptr(),
            self.interpreter.memory().len(),
            width,
        )
    }

    fn resize(&mut self, size: Size) {
        self.size = size;
        if ui::too_small(size) {
            self.pause();
        } else {
            self.tape_base = self.tape_window(size.width).base;
        }
    }

    fn handle_key_event(&mut self, key: KeyEvent) {
        use ratatui as ratatui_crossterm;

        if ui::too_small(self.size) {
            self.quit = matches!(key, key_code_char!('q') | key_code_char!('c', Ctrl));
            return;
        }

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
                SelectItem::Speed => self.speed.faster(),
                _ => {}
            },
            key_code_char!('k') => match self.selected {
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
                if event.ptr_before != event.ptr_after {
                    self.tape_base = self.tape_window(self.size.width).base;
                }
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
        self.tape_base = self.tape_window(self.size.width).base;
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
        self.tape_base = 0;
        self.history.reset();
        self.interpreter.reset();
        self.state = State::initial(&self.interpreter);
    }
}

#[cfg(test)]
mod tests;
