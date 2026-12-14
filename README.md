# termbf

[![Crate Status](https://img.shields.io/crates/v/termbf.svg)](https://crates.io/crates/termbf)

Watch a Brainf\*ck program run in your terminal. Follow the pointer across the tape, see each cell change, and step backward through loops and output.

![Trace view showing the last loop iterations and the completed 38-byte output of termbf.bf](./img/demo.gif)

The demo starts at step 579. Watch cell 06 emit the first `t` at step 715. Once `termbf` appears, playback speeds up to 48 instructions per second and finishes at step 959.

## Installation

```
$ cargo install termbf
```

## Try the demo

From a checkout, run `cargo run --locked` and press `1` to open the bundled `termbf.bf`. Press Space to play, then Up twice to fast-forward. Press Space again to pause and use Left and Right to inspect individual steps. Press `m` to compare the trace with the same cells in Bits view.

Use a terminal at least 80 columns wide and 24 rows tall to see the trace and large output letters together. The minimum is 24×8. Set `NO_COLOR=1` for monochrome highlights.

To record the [demo](./img/demo.tape) with VHS, run `cargo build --locked && vhs img/demo.tape` from the repository root.

## Usage

```
termbf - Terminal Brainf*ck visualizer

Usage: termbf [OPTIONS]

Options:
  -s, --source <FILE>  Open a source file instead of the start menu
      --cells <CELLS>  Number of tape cells (1..=16777216) [default: 30000]
      --strict         Stop on cell overflow or underflow instead of wrapping
      --no-motion      Start with animations disabled
  -h, --help           Print help
  -V, --version        Print version

Input is UTF-8. Each comma reads one byte (zero at EOF). Each dot writes one byte.
Moving off the tape or writing more than 16 MiB of output stops execution.
```

Run `termbf` in a terminal to choose a program with Up, Down, and Enter. Press `n` to start a new source or `o` to enter a UTF-8 file path. Press `1` through `4` to try `termbf.bf`, `hello.bf`, `hello2.bf`, or `echo.bf`. To skip the menu, run `termbf --source path/to/program.bf`.

## Playback

Press Space to play, pause, or replay a finished program. Right and Left pause playback and step forward or back one instruction. Left can undo up to 10,000 successful instructions, including after completion or a runtime error. Up and Down select 4, 16 (default), 48, or 160 instructions per second. Press `r` to reset, Esc to pause, and `q` or Ctrl+C to quit.

Press `a` to toggle animations, or start with `--no-motion`. The trace and output remain visible with animations off. Reset preserves this setting.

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

## Editing

Press `e` to edit the source or `i` to edit the full input, including bytes already read. Playback pauses. The tape and output below the draft belong to the previous run. Playback shortcuts such as Space, `r`, and `q` insert text while editing.

- Use arrows, Home, and End to move. Hold Shift to select or press Ctrl+A to select all. Enter inserts a newline.
- Ctrl+C, Ctrl+X, and Ctrl+V copy, cut, and paste within termbf. Use your terminal's paste command for external text. Bracketed paste inserts multiple lines as one edit and normalizes line endings to LF.
- Ctrl+Z undoes an edit and Ctrl+Y redoes it. Place the cursor on a bracket to highlight its partner. Red marks unmatched brackets.
- Press Esc, then `a` to apply, `d` to discard, or `c` to continue editing. Ctrl+Enter applies directly on terminals that distinguish it from Enter. Unchanged drafts close immediately.

Applying a change resets execution, output, and step history. The file stays unchanged until you save. Discarding a draft preserves the stopped run. If parsing fails, the cursor moves to the error and the previous run stays intact. Opening an invalid source file in an interactive terminal starts the editor. Discarding that initial draft quits.

## Saving and reloading

Press **Ctrl+S** during playback or source editing to save. The editor saves the draft exactly as written, even if it has unmatched brackets. Playback saves the applied source. Saving pauses execution and keeps the current tape, output, and history. Input is separate and stays in memory.

- New programs and bundled samples prompt for a path on first save. Type or paste a path and press Enter. Confirm an overwrite with `y` or cancel with Esc. If saving fails, edit the path and retry.
- `*` marks differences from the last opened or saved source. A saved draft still needs to be applied before it runs.
- **Ctrl+R** reloads the file from disk and resets execution. If a draft is open or the source has unsaved changes, press `d` to discard and reload or Esc to cancel. Read and parse failures leave your work intact.
- When quitting with unsaved source, press `s` to save and quit, `d` to discard, or Esc to stay.

## Brainf\*ck interpreter specification

- Each `,` reads one byte of UTF-8 input. At EOF it writes zero without advancing the input position.
- Each `.` appends one byte. Output is limited to 16 MiB. The next write stops execution and preserves all previous bytes.
- Input shows unread bytes and Output shows the most recent bytes. Output wraps and starts a new line on LF. Other control bytes and incomplete or invalid UTF-8 appear as `\xHH`. For example, three reads and writes of `あ` produce `E3 81 82` and the display shows `あ` once all three bytes arrive.
- The tape starts with 30,000 zeroed byte cells by default. Use `--cells N` to choose a size from 1 to 16,777,216.
- The pointer starts at address 0. Moving past either end always stops execution.
- Cells wrap by default (`255 + 1 = 0` and `0 - 1 = 255`). Use `--strict` to stop on overflow or underflow.
- On a runtime error, the TUI shows the source location and keeps the last successful state. Press `r` to reset. Enter also resets after an error or completion.
- All characters other than the eight basic commands are ignored.

## License

MIT
