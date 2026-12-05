# Mobile resume waits for live terminal output

The mobile terminal used a painted output record to report a live connection.
Reconnecting to an idle terminal can legitimately return no replay records,
leaving the page stuck on Reconnecting. Conversely, painting an intermediate
replay frame does not mean the client has reached live output. The client
could also send input before it had a current picture of the terminal.

The WebSocket sends a ready marker after it drains its initial replay, even
when there are no records to replay. The browser compares the marker with the
renderer cursor and enables input after the resulting frame is painted. An old
lease can still be used once replay completes. Text typed during a gap stays
under Unsent text and is never automatically sent. An incomplete handshake
times out even if the server has already sent an epoch.

Integration tests cover an idle socket's ready marker, replay ordering, and
rejection of a marker ahead of the renderer. A narrow Safari preview exercised
backgrounding, an artificially delayed replay, and typing during the gap.
