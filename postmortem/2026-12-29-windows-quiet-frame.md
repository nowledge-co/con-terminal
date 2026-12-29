# Windows could leave a final terminal write waiting for the next blink

A foreground TUI can write a prompt and then wait indefinitely for input.
A continuous producer kept waking the view, so throughput measurements
missed a stall when the producer went quiet.

On Windows the terminal renderer submits an asynchronous D3D11 staging
copy on a separate device from GPUI. The view notified itself during
render, which did not guarantee a separate frame to drain the copy.
The logs showed pending polls separated by roughly 500 ms. Even a poll
could find the copy unready because the terminal device has no swap
chain to present its command buffer.

Request the next animation frame when a copy is pending or a fresher
frame follows the one just published. When a poll misses and no new
draw was submitted, flush the immediate context without waiting on a
fence. Stop requesting frames once the mailbox drains.

Use the Windows quiet-write fixture as well as continuous streams.
Confirm that each marker becomes visible without another PTY write,
mouse event or focus change. Keep measured desktop pixels separate from
submission counts and physical display latency.
