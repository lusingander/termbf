# termbf

[![Crate Status](https://img.shields.io/crates/v/termbf.svg)](https://crates.io/crates/termbf)

Watch a Brainf\*ck program run in your terminal. Follow the pointer across the tape, see cells change, and step backward through loops and output.

![termbf playing a bundled sample in Trace view](./img/demo.gif)

## Installation

```sh
cargo install --locked termbf
```

## Quick Start

```sh
termbf
```

Press `1` to open a bundled sample and Space to play or pause. Use `h` / `l` to step backward or forward, and `m` to switch memory views. Press `?` for keyboard shortcuts and `q` to quit.

To open your own program:

```sh
termbf --source path/to/program.bf
```

Use an interactive terminal, preferably at least 80 columns × 24 rows.

## Documentation

See the [documentation](https://lusingander.github.io/termbf/) for memory views, editing, command line options, and execution rules.

## License

[MIT](./LICENSE)
