# Short PTY reads amplified transcript work

A line-at-a-time ConPTY run delivered about 65,580 reads for 65,536 writes.
After the recent-output log filled, every append shifted up to 256 KiB in
a String. Decoding each read in isolation also replaced valid UTF-8 split
across reads. Searching held the same lock used by the PTY reader.

Keep the newest 256 KiB of bytes in a deque. Copy a stable query snapshot
under the lock, then decode, strip controls and match after unlocking.
The terminal parser still receives the original bytes immediately.
Tests cover wraparound, split Unicode, oversized input and retained snapshots.

In an optimized append-only fixture, three runs of 65,536 identical 32-byte
writes gave median times of 254 ms to 0.72 ms on Windows and 608 ms to
0.87 ms in Ubuntu WSL. Both buffers returned identical lines. These numbers
exclude parsing, search and presentation. Include auxiliary consumers when
profiling PTY throughput, and test arbitrary read boundaries.
