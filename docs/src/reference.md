# Reference

## Command Line Options

```sh
termbf [OPTIONS]
```

| Option | Meaning |
| --- | --- |
| `-s, --source <FILE>` | Open a UTF-8 source file instead of the start menu. |
| `--cells <N>` | Set the tape size from 1 to 16,777,216 cells (default: 30,000). |
| `--strict` | Stop on cell overflow or underflow instead of wrapping. |

Use `--help` for command line help and `--version` for the installed version.

## Execution Rules

- Cells are unsigned bytes (0–255), initially zero. The pointer starts at address 0.
- Cell values wrap by default: `255 + 1 = 0` and `0 - 1 = 255`. With `--strict`, either operation stops execution.
- Moving past either end of the tape stops execution.
- Each `,` reads one byte of UTF-8 input and writes zero at EOF. Each `.` writes one byte of output.
- Characters other than `>` `<` `+` `-` `.` `,` `[` `]` are ignored. Brackets must match.
- Output is limited to 16 MiB. A runtime error stops execution and preserves the last successful state; you can step backward or reset.

## Text Output

Output is displayed as UTF-8 text. For example, reading and writing `あ` takes three byte reads and three byte writes; the character appears once all three output bytes are present.

LF starts a new line. Other control bytes and incomplete or invalid UTF-8 appear as `\xHH`.
