# Memory Views

Press `m` to cycle through the five views. Use `v` to switch cell values between hexadecimal, decimal, and ASCII; addresses are always decimal.

When there is room below the tape, `Loop 13` means the innermost active loop is on its thirteenth pass. The count starts at one and follows you as you step backward.

On `.`, the current cell flashes white and the byte travels along the output heading. The text updates immediately. On larger screens, the newest letter in the banner forms dot by dot and fades from gold to mint.

Press `h` or Left to undo one instruction. The tape updates immediately. When there is room, a brief label such as `UNDO 27 → 26` shows the change in hexadecimal. Pointer moves and loop jumps retrace their paths, and a removed output byte travels back to its cell.

## Trace

Follow recent pointer moves, cell changes, loops, and input/output from top to bottom. The newest activity is nearest the tape.

A short trail follows the pointer across the tape and fades along its path in Trace. The vertical guide brightens above the current cell. When space allows, arrows count consecutive moves in the visible history. For example, `←6` means six moves to the left.

As you step backward, a highlight moves down the restored path toward the tape. The dots show only the instructions that remain in history.

When `]` jumps back, a violet wave spreads from the pointer. Faint violet shading shows the previous pass wherever its steps are still in history. The dots show the actual path, so you can see where the pointer takes a different route on the next pass. The shading fades when the loop ends.

![Recent pointer movement and cell changes in Trace view](https://raw.githubusercontent.com/lusingander/termbf/master/img/trace.png)

## Bits

Read each cell's eight bits from bit 7 at the top to bit 0 at the bottom. Shorter layouts pack two bits into each row.

On `+` or `-`, a ripple follows the carry or borrow from the lowest bit upward. Bits that turn on flash white. Bits that turn off leave a faint glow in the instruction's color. Stepping backward reverses the ripple. Input and fast playback (48 or 160 instructions per second) highlight all changed bits together.

In the [Bits demo](https://raw.githubusercontent.com/lusingander/termbf/master/img/bits.gif), watch cell 04 as it goes from `3F` to `40` and back. The value updates immediately, then the light travels across the seven bits that changed.

![Cell values shown as bits](https://raw.githubusercontent.com/lusingander/termbf/master/img/bits.png)

## Tape

Read consecutive cells in address order, left to right across each row.

![Consecutive memory cells in Tape view](https://raw.githubusercontent.com/lusingander/termbf/master/img/tape.png)

## Heatmap

See where the pointer has been across the entire tape. Each of the last 64 successful instructions counts one visit at its final pointer address; brighter shading means more visits. Each bin covers a range of addresses, and `◆` marks the current bin.

![Recent pointer visits across a 16-cell tape](https://raw.githubusercontent.com/lusingander/termbf/master/img/heatmap.png)

This example uses `--cells 16` to show activity in a smaller tape.

## Bars

Compare cell values on a fixed scale: zero is empty and 255 fills the column.

![Cell values shown as bars](https://raw.githubusercontent.com/lusingander/termbf/master/img/bars.png)
