# Phone input shifted the terminal on focus

The first physical phone pairing reached the terminal, but tapping the input
shifted the page and made it hard to type. The isolated desktop fixture also
looked stuck. Its PTYs ran `cat` with canonical input and had no prompt or
instructions, so a healthy session looked blank until Return.

Taking control previously focused the textarea after a network request. That
put focus outside the user's tap and left an idle text field onscreen. The
layout responded to the visual viewport height but ignored its vertical
movement when WebKit panned to focus the field.

Phone control now exposes a keyboard button. Its tap opens and focuses the
input area. The viewport's resize and scroll events keep the shell aligned
while the input is open. Releasing control or opening the session list closes
the input area. The isolated acceptance fixture prints a prompt and labels
received lines.

WebKit and Chromium browser fixtures covered opening and closing the input,
a shortened and offset viewport, switching to the session list and back, and
input dispatch. The viewport test models keyboard geometry. Physical Safari
keyboard movement needs device verification.
