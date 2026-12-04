# Large scrollback prevented mobile attachment

The host bounded a terminal checkpoint to 4 MiB. That bound applied to the
entire serialized terminal, including its history. A session could have a
small live grid and still exceed the budget, preventing a phone from opening it.

Ghostty writes a renderable prefix before the remaining history and image
data. When the writer reaches its cap, the host uses the public snapshot
decoder to validate the prefix and identify the exact READY offset. A
distinct record type makes the browser restore just that prefix. The host
assigns the checkpoint's replay position while holding the parser lock.
Other snapshot errors still fail closed. A full checkpoint within the budget
continues to include its history.

The linked native regression feeds a terminal with oversized scrollback and
checks that replay begins at the next cursor. The browser fixture restores
a native prefix containing an incomplete SGR sequence and applies the
remaining bytes to the restored parser. Future changes that cap history or
image transfer must preserve parser continuation independently of the
amount of terminal content sent.
