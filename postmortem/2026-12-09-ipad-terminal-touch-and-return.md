# iPad terminal touch and Return

Opening direct input by touching the terminal depended on precisely hitting
the cursor row. WebKit can also synthesize a mouse click from a touch, so
the click's pointer type alone cannot identify a finger tap. The viewport
now recognizes a stationary single-touch tap in live output, focuses input,
and requests the existing control lease in the same gesture.

The toolbar shows a Return button while direct input is open. It dispatches
the same terminal key as a keyboard and keeps focus in the input field.
A software keyboard that inserts a line break before delivering its input
event now sends Return as a key. Active IME composition still owns its keys.

The browser fixture exercises opening and reopening input, text followed
by Return, and view-only sessions on iPad and iPhone viewport sizes.
