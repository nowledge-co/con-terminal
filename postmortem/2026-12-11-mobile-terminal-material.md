# Mobile terminal controls across screen sizes

Mobile build 222 could open an older desktop's terminal page. Its native build
number did not establish which menu, theme catalog or layout was running. The
shared terminal also moved two toolbar controls into the overflow menu and used
CSS-generated labels there, so those actions followed different presentation
rules. The docked sidebar disappeared by changing its grid and display state in
one frame, and focused iPad inherited the phone's surrounding frame.

Render four explicit icon-and-label rows in the shared terminal menu. Keep one
viewport edge across tablet modes and animate docked navigation on a continuous
display. Preserve hinge geometry and remove collapsed navigation from keyboard
and assistive-technology access. Show a compatibility or retry message if the
theme endpoint is unavailable. Keep scrollback's touch target wide while its
visible grip expands only for a drag or keyboard focus.

Verify the desktop-served page separately from the native companion build. Review
the same terminal fixture in narrow and wide layouts on WebKit and Chromium.
