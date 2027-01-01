# Thick frame under Niri

A Fedora user saw a grey perimeter with Niri borders disabled and
`prefer-no-csd` enabled (#782). con explicitly requested client decoration
on every Linux desktop. Niri honors the client's explicit request when it
offers xdg-decoration. The component root then wraps the workspace with a
client border and reserves 20 logical pixels on each untiled edge. A zero
workspace inset does not remove the outer wrapper.

Ask for server decoration in native Niri sessions. Let GPUI negotiate and
use the actual result for caption controls, including fallback when the
compositor lacks the protocol. Keep other desktops on their existing path
unless the user requests server decoration on Wayland.

Test the request separately from visual acceptance. Compare tiled and
floating windows under Niri with the same scale and focus ring, then verify
the client override. A simulated desktop name checks selection only.
