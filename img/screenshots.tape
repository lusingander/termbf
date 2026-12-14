# From the repository root: cargo build --locked && vhs img/screenshots.tape
# Only the PNGs are used. Keep the recording separate from demo.gif.
Output ./img/screenshots.gif

Set Shell zsh
Set FontSize 18
Set Width 940
Set Height 584
Set Padding 16
Set WindowBar Colorful
Set BorderRadius 16
Set CursorBlink false
Set Framerate 10

Hide
Type@5ms "env -u NO_COLOR ./target/debug/termbf --no-motion"
Enter
Sleep 1s
Show
Screenshot "./img/startup.png"
Sleep 200ms
Type@50ms "obf/termbf.bf"
Sleep 300ms
Screenshot "./img/open.png"
Sleep 200ms
Escape
Sleep 200ms
Type "1"
Sleep 400ms
Screenshot "./img/ready.png"
Sleep 200ms

# Compare views at step 579, cell 02 = 0x27. Heatmap uses a smaller tape below.
Hide
Right@5ms 579
Sleep 1s
Show
Screenshot "./img/trace.png"
Sleep 200ms
Type "m"
Sleep 300ms
Screenshot "./img/bits.png"
Sleep 200ms
Type "m"
Sleep 300ms
Screenshot "./img/tape.png"
Sleep 200ms
Type "m"
Sleep 300ms
Type "m"
Sleep 300ms
Screenshot "./img/bars.png"
Sleep 200ms
Type "m"

# 579 + 162 = 741. Keep the same output and tape while editing.
Hide
Right@5ms 162
Sleep 1s
Show
Screenshot "./img/output.png"
Sleep 200ms
Type "f"
Sleep 300ms
Screenshot "./img/focus.png"
Sleep 200ms
Escape
Sleep 200ms
Type "?"
Sleep 300ms
Screenshot "./img/help.png"
Sleep 200ms
Escape
Sleep 200ms
Type "e"
Down
Sleep 300ms
Screenshot "./img/edit-source.png"
Sleep 200ms
Type "+"
Escape
Sleep 300ms
Screenshot "./img/apply.png"
Sleep 200ms
Type "d"
Sleep 300ms

# The bundled sample has no save path. Cancel before writing anything.
Ctrl+S
Sleep 300ms
Type@20ms "bf/termbf.bf"
Sleep 300ms
Screenshot "./img/save.png"
Sleep 200ms
Enter
Sleep 300ms
Screenshot "./img/overwrite.png"
Sleep 200ms
Escape
Sleep 300ms

# 741 + 218 = 959.
Hide
Right@5ms 218
Sleep 1s
Show
Screenshot "./img/done.png"
Sleep 200ms
Type@100ms "e+"
Escape
Type "a"
Sleep 300ms
Type "q"
Sleep 300ms
Screenshot "./img/quit.png"
Sleep 200ms
Hide
Type "d"
Sleep 500ms

# Edit input and stop after echoing the first byte.
Type@5ms "env -u NO_COLOR ./target/debug/termbf --no-motion --source bf/echo.bf"
Enter
Sleep 1s
Type@100ms "iRust"
Sleep 300ms
Show
Screenshot "./img/edit-input.png"
Sleep 200ms
Escape
Type "a"
Sleep 300ms
Right@100ms 3
Sleep 300ms
Screenshot "./img/input.png"
Sleep 200ms
Type "e"
Sleep 200ms
Ctrl+R
Sleep 300ms
Screenshot "./img/reload.png"
Sleep 200ms
Hide
Escape
Sleep 200ms
Escape
Sleep 200ms
Type "q"
Sleep 500ms

# The first move to the right fails with a single cell.
Type@5ms "env -u NO_COLOR ./target/debug/termbf --no-motion --cells 1 --source bf/termbf.bf"
Enter
Sleep 1s
Right
Sleep 300ms
Show
Screenshot "./img/error.png"
Sleep 200ms
Hide
Type "q"
Sleep 300ms

Type@5ms "env -u NO_COLOR ./target/debug/termbf --no-motion --source tests/data/unmatched.bf"
Enter
Sleep 1s
Show
Screenshot "./img/parse-error.png"
Sleep 200ms
Hide
Escape
Type "d"
Sleep 300ms

# Capture Heatmap with one bin per cell so the sample's activity is visible.
Type@5ms "env -u NO_COLOR ./target/debug/termbf --no-motion --cells 16 --source bf/termbf.bf"
Enter
Sleep 1s
Right@5ms 741
Type@100ms "mmm"
Sleep 1s
Show
Screenshot "./img/heatmap.png"
Sleep 200ms
Hide
Type "q"
