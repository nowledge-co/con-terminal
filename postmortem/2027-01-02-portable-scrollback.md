# Portable scrollback limits

A Linux user set a 200 MB history budget and saw no improvement (#785).
con preserved the native configuration but the portable VT constructor
set only a fixed 10,000-line limit. The library's small byte default still
applied first. Both Linux PTY paths and ConPTY now snapshot both limits
when creating a terminal, using the Ghostty application defaults.
Regression tests read both options back and feed more than 10,000 lines.
When adopting VT options, compare the library defaults with the application
defaults and test retained content as well as parsed configuration.
