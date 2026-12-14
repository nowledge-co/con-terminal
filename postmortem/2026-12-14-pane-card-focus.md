# Pane previews vanished when approached

Tab details showed a focus marker and individual pane rows but registered a
passive tooltip. Leaving the tab removed the card. Even a visible row had no
action to route to the workspace.

Use GPUI hoverable tooltips for split tabs. Resolve the tab by its summary ID
and validate the pane at activation. For inactive tabs, select the pane before
activation schedules native focus. For active tabs, reuse directional pane
navigation's terminal and editor focus path.

Test the pointer journey from the actual tab into a second row, including a
pause longer than the dismissal delay. Rendering a card in isolation cannot
detect the original failure.
