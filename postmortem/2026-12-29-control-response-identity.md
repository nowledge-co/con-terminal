# Validate control replies before reporting success

Review for #669 found that con-cli accepted a decoded JSON-RPC result
without comparing its ID or version to the outgoing request. Each command
uses a fresh connection, but that alone cannot identify a misrouted response.
No user incident was confirmed.

The client rejects mismatched envelopes and conflicting result/error replies
before printing output. It never repeats a write automatically. A failed reply
cannot establish whether the original action took effect.

The regression fixture runs the CLI against a temporary Unix socket and
checks stdout and exit status together, including valid timeouts and failed
shell commands. Keep correlation checks in the shared transport path.
