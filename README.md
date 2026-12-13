# termbf

[![Crate Status](https://img.shields.io/crates/v/termbf.svg)](https://crates.io/crates/termbf)

Terminal Brainf\*ck visualizer

<img src="./img/demo.gif">

## Installation

```
$ cargo install termbf
```

## Usage

```
termbf - Terminal Brainf*ck visualizer

Usage: termbf [OPTIONS] --source <FILE>

Options:
  -s, --source <FILE>  brainf*ck source code file
      --cells <CELLS>  Number of tape cells (1..=16777216) [default: 30000]
      --strict         Stop on cell overflow or underflow instead of wrapping
  -h, --help           Print help
  -V, --version        Print version

Input is UTF-8. Each comma reads one byte (zero at EOF). Each dot writes one byte.
Moving off the tape or writing more than 16 MiB of output stops execution.
```

## Playback

Press Space to play, pause, or replay a finished program. Right pauses and runs one instruction. Up and Down select 4, 16 (default), 48, or 160 instructions per second. Press `r` to reset, Esc to pause, and `q` or Ctrl+C to quit.

To edit input before playback, select Input with Tab and press `e`. Esc applies the text and returns to playback controls.

## Brainf\*ck interpreter specification

- Each `,` reads one byte of UTF-8 input. At EOF it writes zero without advancing the input position.
- Each `.` appends one byte. Output is limited to 16 MiB. The next write stops execution and preserves all previous bytes.
- Input shows unread bytes and Output shows the most recent bytes. The single-line views display control bytes and incomplete or invalid UTF-8 as `\xHH`. For example, three reads and writes of `あ` produce `E3 81 82` and the display shows `あ` once all three bytes arrive.
- The tape starts with 30,000 zeroed byte cells by default. Use `--cells N` to choose a size from 1 to 16,777,216.
- The pointer starts at address 0. Moving past either end always stops execution.
- Cells wrap by default (`255 + 1 = 0` and `0 - 1 = 255`). Use `--strict` to stop on overflow or underflow.
- On a runtime error, the TUI shows the source location and keeps the last successful state. Press Enter on Reset to start over.
- All characters other than the eight basic commands are ignored

## License

MIT
