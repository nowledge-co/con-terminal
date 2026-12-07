# Terminal program icons over SSH

con used the foreground process to choose a pane icon. Over SSH the local
foreground process is the transport, so tabs and panes displayed the connection
icon even when the remote program had its own recognizable terminal title.
Antigravity's `agy` executable also lacked a local identity entry.

We now map `agy` to Google's Antigravity icon. A known remote title or htop
meter header can supply a pane or tab icon while the connection metadata still
identifies SSH. Title evidence wins immediately. A rate-limited screen read
rechecks the htop header because entering or leaving a remote TUI doesn't
change the local foreground process group.

Remote presentation hints carry no agent-session authority. If a remote
program supplies no recognizable hint, the connection icon remains the fallback.
