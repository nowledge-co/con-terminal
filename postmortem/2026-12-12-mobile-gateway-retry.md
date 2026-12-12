# Mobile gateway recovery after overnight tunnel drops

The desktop service stayed running while the Mac's Cloudflare connector
repeatedly lost its QUIC connections overnight. An already loaded terminal
had its own reconnect loop. A companion opening the desktop during an outage
replaced the gateway page with a native error screen that only retried on a tap.
It stayed on the error screen after the tunnel recovered.

Both companions now retry transient network and gateway failures while the
screen is in the foreground, backing off to a 30-second interval. A successful
load resets the delay. Manual retry remains immediate and the existing origin
and persisted pairing are used. Certificate errors retain the normal failure
path.

Desktop Connection settings now report the local listener and provide a
separate HTTPS check for the configured public URL. The check recognizes con's
response marker and identifies a gateway failure or a configured Access sign-in
boundary. This separates a local listener problem from a tunnel or route issue.
