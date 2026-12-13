mod app;
mod event;
mod interpreter;
mod program;
mod ui;
mod widget;

use std::{
    fs::File,
    io::Read,
    sync::{Arc, RwLock},
};

use app::Speed;
use clap::Parser;
use ratatui::{Terminal, backend::Backend};

use crate::{
    app::App,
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

    /// show debug info
    #[arg(long, hide = true)]
    debug: bool,
}

fn run<B: Backend>(
    terminal: &mut Terminal<B>,
    interpreter: Interpreter,
    debug: bool,
) -> Result<(), B::Error> {
    let speed = Arc::new(RwLock::new(Speed::Normal));
    let (_, rx) = event::new(speed.clone());
    App::new(interpreter, speed, debug).start(terminal, rx)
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

    let program = Program::parse(source).unwrap_or_else(|err| {
        eprintln!("{}:{err}", args.source_file);
        std::process::exit(1);
    });
    let interpreter =
        Interpreter::new(program, b"", args.cells, args.strict).unwrap_or_else(|err| {
            eprintln!("termbf: {err}");
            std::process::exit(1);
        });
    let mut terminal = ratatui::init();
    let ret = run(&mut terminal, interpreter, args.debug);

    ratatui::restore();
    ret
}
