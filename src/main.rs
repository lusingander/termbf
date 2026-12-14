mod app;
mod document;
mod event;
mod interpreter;
mod program;
mod theme;
mod ui;
mod widget;

use std::{io::IsTerminal, path::PathBuf};

use clap::Parser;
use ratatui::crossterm::{
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute,
};

use crate::{
    app::App,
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
    /// Open a source file instead of the start menu
    #[arg(short = 's', long = "source", value_name = "FILE")]
    source_file: Option<PathBuf>,

    /// Number of tape cells (1..=16777216)
    #[arg(long, default_value_t = DEFAULT_CELLS)]
    cells: usize,

    /// Stop on cell overflow or underflow instead of wrapping
    #[arg(long)]
    strict: bool,

    /// Disable animations for screenshot capture
    #[arg(long, hide = true)]
    no_motion: bool,

    /// show debug info
    #[arg(long, hide = true)]
    debug: bool,
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let program = Program::parse(String::new()).unwrap();
    let interpreter =
        Interpreter::new(program, b"", args.cells, args.strict).unwrap_or_else(|err| {
            eprintln!("termbf: {err}");
            std::process::exit(1);
        });
    let mut app = App::new(interpreter, args.debug);
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if let Some(path) = args.source_file {
        app.open_document(Document::open(path.clone())?);
        if let Some(error) = app.editor.as_ref().and_then(|draft| draft.error.as_ref())
            && !interactive
        {
            eprintln!("{}:{error}", path.display());
            std::process::exit(1);
        }
    } else {
        app.startup = Some(0);
    }
    if !interactive {
        return Err(std::io::Error::other(
            "termbf requires an interactive terminal",
        ));
    }
    if args.no_motion {
        app.motion.set_enabled(false);
    }
    let mut terminal = ratatui::try_init()?;
    let ret =
        execute!(std::io::stdout(), EnableBracketedPaste).and_then(|()| app.start(&mut terminal));
    let cleanup = execute!(std::io::stdout(), DisableBracketedPaste);

    ratatui::restore();
    ret.and(cleanup)
}
