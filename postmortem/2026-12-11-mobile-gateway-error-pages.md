# Mobile gateway error pages

A Tunnel origin outage can return an HTTP 502 or 530 HTML response rather than
a transport failure. The native companions previously treated that response
as a successfully loaded page and removed the connection cover.

The iOS companion cancels main-frame 5xx responses at the navigation policy
boundary. Android stops the failed main-frame load and keeps the WebView out of
view and accessibility until a successful commit. Both show a native recovery
state and retry the saved desktop URL. A failed subresource leaves the terminal
and its connection handling in place. HTTPS redirects and sign-in responses
continue through the existing navigation policy.

Keep main-frame HTTP and network failures in the same recovery flow. The native
host must render that flow because the desktop page may never have loaded.
