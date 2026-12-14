# From the repository root: cargo build --locked && vhs img/demo.tape
Output ./img/demo.gif

Set Shell zsh
Set FontSize 18
Set Width 940
Set Height 712
Set Padding 16
Set WindowBar Colorful
Set BorderRadius 16
Set Framerate 24

Hide
Type@10ms "env -u NO_COLOR ./target/debug/termbf --source bf/termbf.bf"
Enter
Sleep 1s

# Seek by instruction count so recording starts on the same loop every time.
Right@5ms 579
Sleep 1s
Show

Sleep 800ms
Space
# Follow the loop exit and the first six output bytes at 16 instructions/s.
Sleep 11s
Type "k"
# Finish at 48 instructions/s, then retrace the final . > -------- .
Sleep 5400ms
Left
Sleep 450ms
Left@180ms 8
Left
Sleep 400ms
Left
Sleep 450ms
# Replay the last two letters slowly enough to see them form.
Type "jj"
Space
Sleep 4s
Hide
Type "q"
