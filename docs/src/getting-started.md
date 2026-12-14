# Getting Started

## Installation

Install with [Cargo](https://doc.rust-lang.org/cargo/):

```sh
cargo install --locked termbf
```

Use an interactive terminal, preferably at least **80 columns × 24 rows**. The minimum size is 24 × 8; shrinking below it pauses playback. Set `NO_COLOR=1` for monochrome highlights.

## Try a Sample

Start termbf:

```sh
termbf
```

1. Press `1` to open the bundled `termbf.bf` sample.
2. Press Space to play or pause.
3. Use `h` / `l` or Left / Right to step backward or forward.
4. Press `m` to try another memory view.

Use `j` / `k` or Down / Up to slow down or speed up, and `r` to reset. Stepping backward restores the tape, input position, and output. Up to 10,000 successful instructions can be undone, including after completion or a runtime error.

Press `?` for keyboard shortcuts and `q` to quit.

See [Memory Views](memory-views.md) for what each visualization shows.

## Open Your Own Program

Choose Open from the start menu, or pass a UTF-8 source file:

```sh
termbf --source path/to/program.bf
```

To try input, open the bundled `echo.bf` sample, press `i`, and type some text. Press Esc, then `a` to apply it, and Space to play. See [Editing & Files](editing.md) to change or save a program.

Run `termbf --help` for command line help, or see [Reference](reference.md) for options and execution rules.
