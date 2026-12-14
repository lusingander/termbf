# Editing & Files

## Edit and Run Again

Press `e` to edit the source or `i` to edit the input. Playback pauses; the tape and output below the editor belong to the previous run.

![Editing a source while the previous run remains visible](https://raw.githubusercontent.com/lusingander/termbf/master/img/edit-source.png)

Press Esc, then `a` to apply changes or `d` to discard them. Applying resets the tape, output, and step history. Discarding preserves the paused run. If brackets do not match, the editor points to the error so you can fix it before applying.

Input editing replaces the full input, including bytes already read. Try the bundled `echo.bf` sample to see your text pass through the tape.

![Editing the input for echo.bf](https://raw.githubusercontent.com/lusingander/termbf/master/img/edit-input.png)

Use your terminal's paste command for external text. The editor's Ctrl+C, Ctrl+X, and Ctrl+V use a clipboard within termbf.

## Save and Reload

Press Ctrl+S to save the source. New programs and bundled samples ask for a path on their first save. Input stays in memory and is not saved with the source.

Saving from the editor writes the draft as it stands, including unmatched brackets. Apply it separately to run it. Saving pauses playback and keeps the current tape, output, and step history.

Press Ctrl+R to reload the source from disk and reset execution. If there are edits, termbf asks before discarding them. A failed reload leaves the current work intact.
