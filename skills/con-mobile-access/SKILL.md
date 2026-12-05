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

- Check that the desktop build shows **Settings → General → Mobile Access**.
  Keep the running instance and its workspace intact.
- Use the user's intended hostname, Access identity, and existing connector
  when known. Inspect existing DNS, routes, and Access apps before creating
  resources. Ask only for missing decisions or access. Use an authenticated
  dashboard or a scoped account credential from the local secret store.
- Keep account tokens, tunnel installation commands containing credentials,
  and one-use pairing links out of chat, logs, and files under version control.

## Set up the route

1. Protect the entire hostname with a self-hosted Access application. Use a
   narrow Allow policy for the account or group the user selected. Record the
   Access team name and application AUD.
2. Run the `cloudflared` connector on the same machine as con. Point the
   published hostname to `http://127.0.0.1:7846`, or the user's chosen local
   port. Publish the route only after the Access policy is in place. Avoid
   replacing existing DNS or routes without the user's direction.
3. In con paste the **Public URL**, **Access Team** (the team name or team domain
   copied from Access), **Application Audience**, and **Local Port**.
   Save. Keep the hostname and port consistent with the route.
4. Check the public URL from a signed-out browser. Expect an Access login
   or rejection. The con listener starts when you open pairing on the desktop.

## Pair and confirm

On desktop, choose **Pair Phone (View Only)…** from the command palette to
start the listener and open the pairing sheet. Use **Pair Phone (Control)…**
when the user wants remote input. Scan the QR code with the phone, complete
the Access login, then choose **Pair this device**.

Compare the six-digit code on both screens. Approve on the desktop only after
checking the matching code and verified account. Open a disposable terminal
and check that output updates. For a control pairing, choose **Take control**
on the phone and send a harmless test command to that terminal. Confirm that
desktop input takes control back.

For optional alerts, use **Sessions → Mobile settings → Notifications**.
On iPhone or iPad first open con from its Home Screen shortcut.

## Find the failing layer

| Symptom | First check |
| --- | --- |
| Hostname has no DNS answer | Verify the Tunnel's published hostname in the expected zone |
| Access denies the expected user | Check the signed-in account and exact Allow policy |
| Access works, then an origin error appears | Check connector health, the loopback port, and whether Mobile Access has started |
| con returns to pairing | Check the HTTPS origin, Access team, and AUD. Create a fresh invitation if approval expired |
| Phone opens output but cannot type | Check the pairing has Control permission and choose **Take control** |
| After restart the connection stays unavailable | Choose **Start Mobile Access**. Enable **Reconnect on Launch** only if desired |

Use **Mobile Devices…** to revoke one device or **Stop Mobile Access** to
stop the listener and revoke all devices. For a temporary setup, remove only
the resources created for this test after the user is done.
