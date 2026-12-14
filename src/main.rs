mod app;
mod document;
mod event;
mod interpreter;
mod program;
mod ui;
mod widget;

use std::{io::IsTerminal, path::PathBuf};

use clap::Parser;
use ratatui::crossterm::{
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute,
};

use crate::{
    app::{App, editor::Editor},
    document::Document,
    interpreter::{DEFAULT_CELLS, Interpreter},
    program::Program,
};

/// termbf - Terminal Brainf*ck visualizer
#[derive(Parser)]
#[command(
    version,
    after_help = "Input is UTF-8. Each comma reads one byte (zero at EOF). Each dot writes one byte.\nMoving off the tape or writing more than 16 MiB of output stops execution."
)]
struct Args {
    /// brainf*ck source code file
    #[arg(short = 's', long = "source", value_name = "FILE")]
    source_file: PathBuf,

    /// Number of tape cells (1..=16777216)
    #[arg(long, default_value_t = DEFAULT_CELLS)]
    cells: usize,

    /// Stop on cell overflow or underflow instead of wrapping
    #[arg(long)]
    strict: bool,

    /// Start with animations disabled
    #[arg(long)]
    no_motion: bool,

    /// show debug info
    #[arg(long, hide = true)]
    debug: bool,
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let document = Document::open(args.source_file)?;
    let source = &document.saved;

    let (program, draft) = match Program::parse(source.clone()) {
        Ok(program) => (program, None),
        Err(error) if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => (
            Program::parse(String::new()).unwrap(),
            Some(Editor::invalid_source(source.clone(), error)),
        ),
        Err(error) => {
            eprintln!("{}:{error}", document.path.as_ref().unwrap().display());
            std::process::exit(1);
        }
    };
    let interpreter =
        Interpreter::new(program, b"", args.cells, args.strict).unwrap_or_else(|err| {
            eprintln!("termbf: {err}");
            std::process::exit(1);
        });
    let mut app = App::new(interpreter, args.debug);
    app.editor = draft;
    if args.no_motion {
        app.motion.toggle();
    }
    app.document = document;
    let mut terminal = ratatui::init();
    let ret =
        execute!(std::io::stdout(), EnableBracketedPaste).and_then(|()| app.start(&mut terminal));
    let cleanup = execute!(std::io::stdout(), DisableBracketedPaste);

    ratatui::restore();
    ret.and(cleanup)
}
