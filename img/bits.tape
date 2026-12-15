# From the repository root: cargo build --locked && vhs img/bits.tape
Output ./img/bits.gif

Set Shell zsh
Set FontSize 18
Set Width 940
Set Height 584
Set Padding 16
Set WindowBar Colorful
Set BorderRadius 16
Set CursorBlink false
Set Framerate 30

Hide
Type@5ms "env -u NO_COLOR ./target/debug/termbf --source bf/termbf.bf"
Enter
Sleep 1s
Type "m"
# Step 498 leaves cell 04 at 0x3D.
Right@5ms 498
Sleep 1s
Show

Sleep 350ms
Right@300ms 2
Sleep 150ms
# Carry from 0x3F to 0x40, undo it, then replay it.
Right
Sleep 600ms
Left
Sleep 600ms
Right
Sleep 650ms
Hide
Type "q"
