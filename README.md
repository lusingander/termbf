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
```

## Brainf\*ck interpreter specification

- EOF returns 0
- The tape starts with 30,000 zeroed byte cells by default. Use `--cells N` to choose a size from 1 to 16,777,216.
- The pointer starts at address 0. Moving past either end always stops execution.
- Cells wrap by default (`255 + 1 = 0` and `0 - 1 = 255`). Use `--strict` to stop on overflow or underflow.
- On a runtime error, the TUI shows the source location and keeps the last successful state. Press Enter on Reset to start over.
- All characters other than the eight basic commands are ignored

## License

MIT
