---
name: con-mobile-access
description: Set up con Mobile Access for the first time, connect a phone or tablet through Cloudflare Tunnel and Access, pair and test a device, or troubleshoot login, tunnel, and reconnect failures.
---

# Connect a phone to con

Use the current [Mobile Access guide](https://con.nowledge.co/docs/mobile-access/)
for the con interface. Before changing Cloudflare resources, read the current
[Access application guide](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/self-hosted-public-app/)
and [Tunnel guide](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/get-started/create-remote-tunnel/).

## Reuse first

- Check that the desktop build shows **Settings → Mobile** (under **General** in older releases).
  Keep the running instance and its workspace intact.
- Use the user's intended hostname, Access identity, and existing connector
  when known. Default to a session-only connector. Install or enable a login item or OS service only when the user explicitly asks for unattended access after restarts. In that case, check the connector service and con’s Reconnect on Launch setting. Inspect existing DNS, routes, and Access apps before creating
  resources. Ask only for missing decisions or access. Use an authenticated
  dashboard or a scoped account credential from the local secret store.
- Keep account tokens, tunnel installation commands containing credentials,
  and one-use pairing links out of chat, logs, and files under version control.

## Choose a connection

Use the existing configured route first. For a first trial on an unconfigured
desktop, offer a temporary [Quick Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/).
It needs no Cloudflare account or domain. For daily use, a saved address,
or reconnection after restarts, choose the stable route below.

For a trial, check the local port selected in con (default 7846). Start
`cloudflared tunnel --url http://127.0.0.1:7846` on the same computer,
substituting the selected port. Use a clean connector environment if the user
already has cloudflared configuration; preserve their configuration and services.
Enter the generated HTTPS trycloudflare.com origin in **Public URL**, save,
then follow **Pair and confirm** below. Keep this connector running until the
user finishes. When the trial ends, stop only the connector process started for this trial. Stopping it ends this route. A newly generated hostname requires
a fresh pairing. Never replace a configured Access-protected route with a trial.

## Set up a stable route

1. Run the connector on the desktop. Point the published HTTPS hostname to
   `http://127.0.0.1:7846`. Preserve existing DNS, routes and Access policies.
2. Open **Connection settings…** in Mobile Access, enter the Public URL, and save. If the user has configured
   Cloudflare Access, enter its team domain and AUD under Advanced settings.
   A new Tunnel-only setup requires neither field.
3. Start pairing to bring up the listener. A signed-out browser can see the
   pairing page, or the Access login if that policy is configured. Terminal
   data requires an approved device in both configurations.

## Pair and confirm

On desktop, choose **Pair Phone (Control)…** from the command palette to
start the listener and open the pairing sheet. Choose **Pair Phone (View Only)…** for read-only access. Scan the QR code with the phone, complete
any configured Access login, then choose **Pair this device**.

Compare the six-digit code on both screens. Approve on the desktop only after
checking the matching code and, if present, verified account. Open a disposable terminal
and check that output updates. For a control pairing, tap **Type** or the live input line on the phone and send a harmless test command to that terminal. Confirm that
desktop input takes control back.

For optional alerts, use **Sessions → Mobile settings → Notifications**.
For the iOS companion, enable notifications inside the paired session and complete the Apple permission and enrollment prompts. In Safari, first open con from its Home Screen shortcut.

## Find the failing layer

In **Connection settings**, compare the local service indicator with **Check
public URL**. A running local service does not guarantee the public route
works. If both are healthy now, check the connector logs at the time of the
failure. Repeated QUIC handshake timeouts indicate a connector-to-edge
problem. Test HTTP/2 on that connector before changing the default for an
existing route. Keep the same hostname and local origin.
[Cloudflare Tunnel troubleshooting](https://developers.cloudflare.com/tunnel/troubleshooting/)

| Symptom | First check |
| --- | --- |
| Hostname has no DNS answer | Verify the Tunnel's published hostname in the expected zone |
| Access denies the expected user | Check the signed-in account and exact Allow policy |
| Access works, then an origin error appears | Check connector health, the loopback port, and whether Mobile Access has started |
| con returns to pairing | Check the HTTPS origin, Access team, and AUD. Create a fresh invitation if approval expired |
| Phone opens output but cannot type | Check the pairing has Control permission and tap **Type** on a phone or **Take control** on a wider screen |
| After restart the connection stays unavailable | Choose **Start Mobile Access**. Enable **Reconnect on Launch** only if desired |

Use **Mobile Devices…** to revoke one device or **Stop Mobile Access** to
stop the listener and revoke all devices. For a temporary setup, remove only
the resources created for this test after the user is done.
