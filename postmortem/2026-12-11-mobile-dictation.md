# Mobile dictation in a live terminal

Direct input forwards text and clears the WebView textarea. A dictation engine
can treat the same field as an editable transcript and revise earlier words in
place. Clearing the field interrupts those revisions. iOS WebKit does not
reliably expose a composition boundary for system dictation.

Give the existing local composer a discoverable dictation entry and let users
choose it as their default for terminal taps and the keyboard button. Keep
direct key forwarding available for TUI shortcuts. Never approximate transcript
revisions with remote Backspace because a TUI can interpret it as a shortcut.
Browser verification applied incremental and replacement input to the local
field, then checked that Insert sent only the final transcript.

Let the editable field take the full width from the first line and grow without
moving controls sideways. Keep actions in a separate row and make Return
available once the draft is inserted.
