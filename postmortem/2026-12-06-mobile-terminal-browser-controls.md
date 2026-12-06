# Browser controls occupied the mobile terminal

Opening a paired desktop displayed Safari’s domain and action bars on iPhone.
Android also sent ordinary connections to a browser Custom Tab. A full-screen
presentation controlled the size of the browser controller, while the browser
still owned its controls. Testing the mobile site in a browser missed the
native entry-point problem.

The companions now host the desktop-served Ghostty renderer in their own
WebKit or Android WebView. A normal return goes to Desktops. The app owns
its persistent website storage, so users upgrading from a browser session
may need to pair again. Android browser notifications still use the explicit
browser entry point.

Review changes to this boundary in the installed companion. Connect through
the native launcher, wait for terminal cells to paint, inspect both edges of
the window and return to the native desktop list. Browser screenshots alone
cannot verify this path.
