# iOS notification relay

The desktop sends a fixed event kind and opaque surface UUID to `https://con-push.nowledge.co`. Terminal text, paths, account identity and desktop origins stay on the paired devices. The Worker holds a production, topic-specific Apple Push Notifications key for `co.nowledge.terminal.mobile`.

A paired Safari session starts enrollment on a button press and remembers a ten-minute random challenge at its own origin. The companion checks its saved desktop, asks for permission, then posts the APNs device token and a fresh route UUID to `/v1/enroll`. Apple delivers the sealed twelve-hour capability to the device. The HTTP caller only receives a status code. The app opens its original desktop with the capability and challenge in a fragment. The page clears both from the URL and submits the capability only after matching its locally initiated challenge and authenticating the desktop session.

Native subscriptions share the existing device grant, current surface permissions, foreground-view suppression and revocation logic. The Worker accepts two activity kinds. It authenticates the sealed ticket, uses the fixed production topic and rate-limits registration and delivery. APNs rejects unregistered devices and the desktop drops expired subscriptions. Re-enroll after an expired grant. A notification handed to Apple before revocation can still arrive; opening the surface always requires live desktop access.

## Deploy

From this directory, configure Wrangler secrets `APNS_PRIVATE_KEY` (the PEM), `APNS_KEY_ID`, `APPLE_TEAM_ID` and `RELAY_SEAL_KEY` (32 random bytes encoded in base64). Run `node --test worker.test.mjs`, then `wrangler deploy`. Rotating the seal key invalidates prior tickets. The relay requires no KV/database. Live Worker tails report unexpected provider status and known error categories. The config disables persistent Worker observability. Keep request bodies, APNs device tokens and ticket values out of logs.

Verify a physical TestFlight build with display locked, then tap the alert and verify the target surface. Revoke the device on desktop and trigger another event. Enabling notifications requires a desktop version that exposes the native subscription endpoint.
