# Memory Views

Press `m` to cycle through the five views. Use `v` to switch cell values between hexadecimal, decimal, and ASCII; addresses are always decimal.

## Trace

Follow recent pointer moves, cell changes, loops, and input/output from top to bottom. The newest activity is nearest the tape.

A short trail follows the pointer across the tape and fades along its path in Trace. The vertical guide brightens above the current cell. When space allows, arrows count consecutive moves in the visible history. For example, `←6` means six moves to the left.

![Recent pointer movement and cell changes in Trace view](https://raw.githubusercontent.com/lusingander/termbf/master/img/trace.png)

## Bits

Read each cell's eight bits from bit 7 at the top to bit 0 at the bottom. Shorter layouts pack two bits into each row.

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
