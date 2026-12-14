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
      --no-motion      Start with animations disabled
  -h, --help           Print help
  -V, --version        Print version

Input is UTF-8. Each comma reads one byte (zero at EOF). Each dot writes one byte.
Moving off the tape or writing more than 16 MiB of output stops execution.
```

## Playback

Press Space to play, pause, or replay a finished program. Right and Left pause playback and step forward or back one instruction. Left can undo up to 10,000 successful instructions, including after completion or a runtime error. Up and Down select 4, 16 (default), 48, or 160 instructions per second. Press `r` to reset, Esc to pause, and `q` or Ctrl+C to quit.

Press `a` to toggle animations, or start with `--no-motion`. The trace and output remain visible with animations off. Reset preserves this setting.

To edit input before playback, press `i` or select Input with Tab and press `e`. Esc applies the text and returns to playback controls.

The highlighted instruction is the first command before playback, the last executed command during playback, or the failing command on error. The tape shows decimal addresses. Press `v` to cycle values through hexadecimal, decimal, and ASCII. ASCII shows a space as `SP` and nonprinting bytes as `.`. The detail row keeps the hexadecimal value and the last operation visible.

Press `m` to cycle through five memory views without interrupting playback.

| View | What to read |
|---|---|
| Trace | Follow recent pointer moves and cell changes from top to bottom. |
| Bits | Read each cell from bit 7 at the top to bit 0 at the bottom. Short layouts pack two bits per row. |
| Tape | Read consecutive addresses across each row. The highlighted cell stays in the same column as in Trace. |
| Heatmap | Each of the last 64 successful instructions adds one visit at its final pointer address. Bins cover the entire tape from left to right, then top to bottom. Denser shading means more visits. `◆` marks the current bin and the legend gives its visit count. |
| Bars | Compare values on a fixed scale. Zero is empty and 255 fills the column. |

Heatmap shows the address range and cells per bin. For example, `46-47 cells/bin` means each bin covers 46 or 47 consecutive addresses. If there is too little room for a visualization, the tape remains visible.

Press `f` to toggle focus mode. Esc leaves focus mode without interrupting playback. Press `?` to pause and view keyboard shortcuts. Use Up and Down to scroll through help on small screens. Esc closes help and leaves playback paused.

Use Page Up and Page Down to review output. End follows the latest output again. If the terminal shrinks below 24 columns or 8 rows, playback pauses. Enlarge it and press Space to resume.

## Brainf\*ck interpreter specification

- Each `,` reads one byte of UTF-8 input. At EOF it writes zero without advancing the input position.
- Each `.` appends one byte. Output is limited to 16 MiB. The next write stops execution and preserves all previous bytes.
- Input shows unread bytes and Output shows the most recent bytes. Output wraps and starts a new line on LF. Other control bytes and incomplete or invalid UTF-8 appear as `\xHH`. For example, three reads and writes of `あ` produce `E3 81 82` and the display shows `あ` once all three bytes arrive.
- The tape starts with 30,000 zeroed byte cells by default. Use `--cells N` to choose a size from 1 to 16,777,216.
- The pointer starts at address 0. Moving past either end always stops execution.
- Cells wrap by default (`255 + 1 = 0` and `0 - 1 = 255`). Use `--strict` to stop on overflow or underflow.
- On a runtime error, the TUI shows the source location and keeps the last successful state. Press `r` to reset.
- All characters other than the eight basic commands are ignored

## License

MIT
