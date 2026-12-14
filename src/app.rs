pub(crate) mod editor;
pub(crate) mod files;
mod history;
mod motion;
pub(crate) mod startup;

use std::{
    io,
    time::{Duration, Instant},
};

use crate::program::Program;
use editor::{Editor, Target};
use files::{Action, Dialog};
use history::History;
pub(crate) use history::RECENT_LIMIT;
use laurier::{key_code, key_code_char};
pub(crate) use motion::Scene;
use ratatui::{
    Terminal,
    backend::Backend,
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    layout::Size,
};

use crate::{
    document::Document,
    event::{self, Clock, Speed},
    interpreter::{Change, Interpreter, RuntimeError, StepEvent},
    theme::ColorTheme,
    ui,
    widget::memory::{TapeWindow, ValueFormat},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Trace,
    Bits,
    Tape,
    Heatmap,
    Bars,
}

impl View {
    pub fn next(self) -> Self {
        match self {
            Self::Trace => Self::Bits,
            Self::Bits => Self::Tape,
            Self::Tape => Self::Heatmap,
            Self::Heatmap => Self::Bars,
            Self::Bars => Self::Trace,
        }
    }
}

pub struct App {
    pub theme: ColorTheme,
    pub view: View,
    pub focus: bool,
    pub help_scroll: Option<usize>,
    pub state: State,
    pub rewind_notice: Option<&'static str>,
    pub editor: Option<Editor>,
    clipboard: String,
    pub document: Document,
    pub startup: Option<usize>,
    pub dialog: Option<Dialog>,
    pub message: Option<String>,
    pub interpreter: Interpreter,
    pub output: ui::OutputView,
    history: History,
    pub motion: motion::Motion,
    pub speed: Speed,
    pub value_format: ValueFormat,
    pub debug: bool,
    pub monochrome: bool,
    size: Size,
    tape_base: usize,
    quit: bool,
}

impl App {
    pub fn new(interpreter: Interpreter, debug: bool) -> App {
        App {
            theme: ColorTheme::default(),
            state: State::initial(&interpreter),
            rewind_notice: None,
            editor: None,
            clipboard: String::new(),
            startup: None,
            dialog: None,
            message: None,
            document: Document::detached("untitled", interpreter.program().source()),
            interpreter,
            output: ui::OutputView::new(),
            history: History::default(),
            motion: motion::Motion::default(),
            speed: Speed::default(),
            view: View::Trace,
            focus: false,
            help_scroll: None,
            value_format: ValueFormat::Hex,
            debug,
            monochrome: false,
            tape_base: 0,
            size: Size::new(80, 24),
            quit: false,
        }
    }

    pub fn recent(&self) -> impl Iterator<Item = &StepEvent> {
        self.history.recent()
    }

    pub fn iteration(&self) -> Option<usize> {
        self.history.iteration().map(|pass| pass.number)
    }

    pub fn loop_echo(
        &self,
        exit_age: Option<usize>,
    ) -> Option<impl Iterator<Item = (usize, &StepEvent)>> {
        self.history
            .loop_echo(self.interpreter.total_step_count(), exit_age)
    }

    pub fn start<B: Backend<Error = io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> io::Result<()> {
        self.resize(terminal.size()?);
        if self.startup.is_none()
            && self.editor.is_none()
            && self.size.width >= 40
            && !ui::too_small(self.size)
        {
            self.motion.transition(Scene::Intro);
        }
        self.monochrome = ratatui::crossterm::style::Colored::ansi_color_disabled_memoized();
        self.run(30, Instant::now, event::wait, |app| {
            terminal.draw(|frame| ui::render(frame, app))?;
            Ok(())
        })
    }

    fn run(
        &mut self,
        fps: u32,
        now: impl Fn() -> Instant,
        mut wait: impl FnMut(Option<Duration>) -> io::Result<Option<Event>>,
        mut draw: impl FnMut(&Self) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut last = now();
        let mut clock = Clock::new(last, fps);
        draw(self)?;
        clock.drawn(now());
        loop {
            let running = self.state == State::Running;
            let speed = self.speed;
            let before_wait = now();
            let mut timeout = running.then(|| clock.timeout(before_wait, speed));
            let animating = self.motion.active();
            if animating {
                let frame = clock.frame_timeout(before_wait);
                timeout = Some(timeout.map_or(frame, |step| step.min(frame)));
            }
            let event = wait(timeout)?;
            let time = now();
            self.motion.elapse(time.duration_since(last));
            last = time;
            let mut redraw = match event {
                Some(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    self.handle_key_event(key);
                    if self.quit {
                        return Ok(());
                    }
                    true
                }
                Some(Event::Paste(text)) => {
                    if let Some(Dialog::Path(_, path)) = &mut self.dialog {
                        if !text.chars().any(char::is_control) {
                            path.push_str(&text);
                        }
                        true
                    } else if self.dialog.is_none()
                        && let Some(editor) = &mut self.editor
                        && !editor.confirm
                    {
                        editor.insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
                        true
                    } else {
                        false
                    }
                }
                Some(Event::Resize(width, height)) => {
                    self.resize(Size::new(width, height));
                    true
                }
                _ => false,
            };
            if running != (self.state == State::Running) || speed != self.speed {
                clock.restart(time);
            }
            if self.state == State::Running && clock.step_due(time, self.speed) {
                self.advance(State::Running);
                redraw |= self.state != State::Running;
            }
            redraw |= animating && !self.motion.active();
            if redraw || clock.frame_due(time) || (animating && clock.frame_timeout(time).is_zero())
            {
                draw(self)?;
                self.motion.drawn();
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
            self.output.update(self.interpreter.output(), size.width);
        }
        self.motion.clear();
    }

    fn edit_key(&mut self, key: KeyEvent) {
        let draft = self.editor.as_mut().unwrap();
        if draft.confirm {
            match key.code {
                KeyCode::Char('d') => {
                    self.quit = draft.initial;
                    self.editor = None;
                }
                KeyCode::Char('c') | KeyCode::Esc => draft.confirm = false,
                KeyCode::Char('a') => self.apply_edit(),
                _ => {}
            }
        } else if key.code == KeyCode::Esc
            || (key.code == KeyCode::Enter && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            let changed = match draft.target {
                Target::Source => {
                    draft.initial || draft.text != self.interpreter.program().source()
                }
                Target::Input => draft.text.as_bytes() != self.interpreter.input(),
            };
            if !changed {
                self.editor = None;
            } else if key.code == KeyCode::Esc {
                draft.confirm = true;
            } else {
                self.apply_edit();
            }
        } else {
            draft.key(key, &mut self.clipboard);
        }
    }

    fn apply_edit(&mut self) {
        let draft = self.editor.as_mut().unwrap();
        match draft.target {
            Target::Source => match Program::parse(draft.text.clone()) {
                Err(error) => {
                    draft.report(error);
                    return;
                }
                Ok(program) => {
                    self.install_program(program);
                }
            },
            Target::Input => {
                self.interpreter.set_input(draft.text.as_bytes());
                self.reset();
            }
        }
        self.editor = None;
    }

    fn handle_key_event(&mut self, key: KeyEvent) {
        self.message = None;
        if ui::too_small(self.size) {
            if self.editor.is_none()
                && self.dialog.is_none()
                && matches!(key, key_code_char!('q') | key_code_char!('c', Ctrl))
            {
                self.request_quit();
            }
            return;
        }
        if self.dialog.is_some() {
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                self.dialog_key(key.code);
            }
            return;
        }
        let key = if self.editor.is_none() && key.modifiers.is_empty() {
            let code = match key.code {
                KeyCode::Char('h') => KeyCode::Left,
                KeyCode::Char('j') => KeyCode::Down,
                KeyCode::Char('k') => KeyCode::Up,
                KeyCode::Char('l') => KeyCode::Right,
                code => code,
            };
            KeyEvent { code, ..key }
        } else {
            key
        };
        if let Some(selected) = self.startup {
            return self.startup_key(key, selected);
        }
        if self.help_scroll.is_none()
            && self
                .editor
                .as_ref()
                .is_none_or(|e| !e.confirm && e.target == Target::Source)
        {
            match key {
                key_code_char!('s', Ctrl) => return self.save(Action::Save),
                key_code_char!('r', Ctrl) => return self.request_reload(),
                _ => {}
            }
        }
        if self.editor.is_some() {
            self.edit_key(key);
            return;
        }

        if let Some(offset) = self.help_scroll {
            return self.help_key(key, offset);
        }
        self.playback_key(key);
    }

    fn help_key(&mut self, key: KeyEvent, offset: usize) {
        let last = ui::help::max_scroll(self, self.size.height);
        self.help_scroll = match key {
            key_code!(KeyCode::Esc) | key_code_char!('?') => None,
            key_code!(KeyCode::Up) => Some(offset.min(last).saturating_sub(1)),
            key_code!(KeyCode::Down) => Some((offset + 1).min(last)),
            key_code_char!('c', Ctrl) => {
                self.request_quit();
                None
            }
            _ => Some(offset),
        };
    }

    fn playback_key(&mut self, key: KeyEvent) {
        self.rewind_notice = None;
        self.motion.interrupt();
        match key {
            key_code_char!('q') | key_code_char!('c', Ctrl) => self.request_quit(),
            key_code!(KeyCode::Esc) if self.focus => self.focus = false,
            key_code!(KeyCode::Esc) => self.pause(),
            key_code_char!('?') => {
                self.pause();
                self.help_scroll = Some(0);
            }
            key_code_char!('f') => self.focus = !self.focus,
            key_code_char!(' ') => self.toggle_playback(),
            key_code!(KeyCode::Up) => self.speed.faster(),
            key_code!(KeyCode::Down) => self.speed.slower(),
            key_code!(KeyCode::PageUp | KeyCode::PageDown) => {
                self.output.page(
                    ui::output_height(self.size, self),
                    key.code == KeyCode::PageDown,
                );
            }
            key_code!(KeyCode::End) => self.output.end(),
            key_code!(KeyCode::Left) => {
                self.pause();
                match self.step_back() {
                    Ok(StepEvent {
                        change: Change::Output { byte },
                        ptr_before,
                        ..
                    }) => {
                        self.motion.transition(Scene::ReturnOutput {
                            byte,
                            addr: ptr_before,
                        });
                    }
                    Ok(_) => {}
                    Err(reason) => self.rewind_notice = Some(reason),
                }
            }
            key_code!(KeyCode::Right) => self.step_forward(),
            key_code_char!('m') => self.view = self.view.next(),
            key_code_char!('v') => self.value_format = self.value_format.next(),
            key_code_char!('r') => self.reset_playback(),
            key_code_char!('e') | key_code_char!('i') => {
                self.pause();
                self.motion.clear();
                let (target, text) = if key.code == KeyCode::Char('e') {
                    (
                        Target::Source,
                        self.interpreter.program().source().to_owned(),
                    )
                } else {
                    (
                        Target::Input,
                        String::from_utf8_lossy(self.interpreter.input()).into_owned(),
                    )
                };
                self.editor = Some(Editor::new(target, text));
            }
            key_code!(KeyCode::Enter) if matches!(self.state, State::Done | State::Error(_)) => {
                self.reset_playback()
            }
            _ => {}
        }
    }

    fn pause(&mut self) {
        if self.state == State::Running {
            self.state = State::Paused;
            self.motion.transition(Scene::Pause);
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
        self.motion.transition(Scene::Play);
    }

    fn step_forward(&mut self) {
        if matches!(self.state, State::Done | State::Error(_)) {
            return;
        }
        self.advance(State::Paused);
    }

    fn advance(&mut self, active: State) {
        match self.interpreter.step() {
            Ok(Some(event)) => {
                let base = self.tape_base;
                if event.ptr_before != event.ptr_after {
                    self.tape_base = self.tape_window(self.size.width).base;
                }
                if matches!(event.change, Change::Output { .. }) {
                    self.output
                        .update(self.interpreter.output(), self.size.width);
                }
                let rate = if active == State::Running {
                    self.speed.rate()
                } else {
                    4
                };
                self.motion.start(event, base != self.tape_base, rate);
                self.history
                    .record(event, self.interpreter.total_step_count());
                if !self.interpreter.end() {
                    self.state = active;
                    return;
                }
            }
            Err(err) => {
                self.motion.clear();
                self.state = State::Error(err);
                self.motion.transition(Scene::Error);
                return;
            }
            Ok(None) => {}
        }
        self.state = State::Done;
        if self.interpreter.output().is_empty() {
            self.motion.interrupt();
        } else {
            self.motion.transition(Scene::Finish);
        }
    }

    fn step_back(&mut self) -> Result<StepEvent, &'static str> {
        let event = self.history.pop_undo().ok_or_else(|| {
            if self.interpreter.total_step_count() == 0 {
                "At start of program"
            } else {
                "History limit reached"
            }
        })?;
        self.motion.clear();
        self.interpreter.undo(event);
        if matches!(event.change, Change::Output { .. }) {
            self.output
                .update(self.interpreter.output(), self.size.width);
        }
        self.tape_base = self.tape_window(self.size.width).base;
        self.state = if self.interpreter.total_step_count() == 0 {
            State::Ready
        } else {
            State::Paused
        };
        Ok(event)
    }

    fn reset_playback(&mut self) {
        let scene = (self.motion.enabled() && self.interpreter.total_step_count() > 0).then(|| {
            Scene::Reset {
                window: self.tape_window(self.size.width),
                trail: self.recent().map(|e| e.ptr_after).collect(),
            }
        });
        self.reset();
        if let Some(scene) = scene {
            self.motion.transition(scene);
        }
    }

    fn reset(&mut self) {
        self.interpreter.reset();
        self.reset_views();
    }

    fn reset_views(&mut self) {
        self.rewind_notice = None;
        self.tape_base = 0;
        self.output = ui::OutputView::new();
        self.motion.clear();
        self.history.reset();
        self.state = State::initial(&self.interpreter);
    }
}

#[cfg(test)]
mod tests;
