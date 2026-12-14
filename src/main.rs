mod app;
mod event;
mod interpreter;
mod program;
mod ui;
mod widget;

use std::{
    fs::File,
    io::{IsTerminal, Read},
};

use clap::Parser;
use ratatui::crossterm::{
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute,
};

use crate::{
    app::{App, editor::Editor},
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
    source_file: String,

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

fn read_source_file(file: &str) -> std::io::Result<String> {
    let mut f = File::open(file)?;
    let mut source = String::new();
    f.read_to_string(&mut source)?;
    Ok(source)
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let source = read_source_file(&args.source_file)?;

    let (program, draft) = match Program::parse(source.clone()) {
        Ok(program) => (program, None),
        Err(error) if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => (
            Program::parse(String::new()).unwrap(),
            Some(Editor::invalid_source(source, error)),
        ),
        Err(error) => {
            eprintln!("{}:{error}", args.source_file);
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
    app.filename = std::path::Path::new(&args.source_file)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let mut terminal = ratatui::init();
    let ret =
        execute!(std::io::stdout(), EnableBracketedPaste).and_then(|()| app.start(&mut terminal));
    let cleanup = execute!(std::io::stdout(), DisableBracketedPaste);

    ratatui::restore();
    ret.and(cleanup)
}
