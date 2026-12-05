# Mobile Access

Open your running con terminals from a phone or tablet. Start with a view-only
pairing to check output while away from your desk. Pair with control when you
also want to type, respond to a prompt, or attach an image.

Mobile Access is a web preview for supported desktop builds. Look for
**Mobile Access** under **Settings → General** on the computer that runs con.
Keep that computer awake, with con and its Tunnel connector running.

If you use an agent to help with first-time setup, install the Mobile Access
skill in its workspace:

```sh
npx skills add nowledge-co/con-terminal --skill con-mobile-access
```

## Set up the connection

Use a hostname in a domain you manage through Cloudflare, such as
`mobile.example.com`.

1. Create a self-hosted Cloudflare Access application for the entire hostname.
   Add an **Allow** policy limited to the accounts that should be able to sign
   in. Set up this policy before publishing the Tunnel route.
   [Cloudflare Access setup](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/http-apps/self-hosted-public-app/).
2. Run the Cloudflare Tunnel connector on the same computer as con. Add a
   published application route for that hostname with
   `http://127.0.0.1:7846` as its service URL.
   [Cloudflare Tunnel setup](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/get-started/create-remote-tunnel/).
3. Open **Settings → General → Mobile Access** in con, fill in the fields
   below, then save. Open a pairing sheet to start the local listener when
   you are ready to connect.

| Setting | What to enter |
| --- | --- |
| Public URL | The HTTPS origin for your hostname, such as `https://mobile.example.com` |
| Access Team | Your team name or the team domain copied from Access, such as `example-team.cloudflareaccess.com` |
| Application Audience | The **AUD** tag from the self-hosted Access application |
| Local Port | The service port from the Tunnel route, `7846` in this example |

## Pair a device

1. On the desktop, open the **Workspace** menu and choose **Pair Phone (View Only)…**
   or **Pair Phone (Control)…**. Settings → General → Mobile Access also offers a view-only pairing button after the connection settings are saved.
2. Scan the QR code or use **Copy link** to open it on your device. Sign in
   through Access and choose **Pair this device**.
3. Check the account shown on the desktop and compare the six-digit code on
   both screens. Choose **Allow** when they match. Closing the desktop prompt
   cancels a pending invitation.

Treat the one-use pairing link as private. Create a fresh link if it expires.

## Work from your phone

Open **Sessions** to find terminals grouped by their desktop window and tab.
For a tab with multiple panes, choose **Preview panes** to see a snapshot of
each pane and open a terminal. Other terminals stacked in the same pane are
listed below its preview.
Scroll to read earlier output and use **Back to live** to return to the running
terminal. On phones, **Back to live** appears below the output while reading
history. **Fit terminal width** changes how the grid is drawn on the phone
and keeps the desktop terminal size. Use **Select text** to copy visible output.
On phones, open **•••** for both actions. The terminal uses bundled OpenMono
Nerd. **Sessions → Mobile settings → Appearance** follows the device by default,
with **Paper Light** in light mode and **Flexoki Dark** in dark mode. Choose
either theme to keep it throughout the day, or choose **Desktop terminal**
to see the host palette. The browser remembers your choice. Programs retain
their explicit RGB colors in each mode.

Open **Sessions** to browse shared terminals. A split tab shows a pane count; tap it to preview the panes. A pane with stacked surfaces lists each terminal separately. Only terminals shared with this device appear.

For a control pairing, choose **Take control**. On phones, the button in the
terminal header becomes **Type** once control is granted. Tap it to
type or attach an image. Tap **Done** to return
to the full-height terminal. The desktop can take control back through terminal
input. Direct typing appears at the terminal cursor. Choose **Draft** to edit
a longer prompt locally, then **Insert into terminal** to paste it. Return is a
separate terminal key. The key strip includes **Esc**, **Tab** and the arrow keys. Tap **Ctrl**
before the next key to send a Control combination. On narrow screens, scroll
the key strip to reach more keys. **Sessions → Mobile settings** controls when
terminal keys are shown within the input area.

Paste or choose an image to preview it. **Insert path** uploads the image and
pastes its quoted path into the active terminal. Press Return yourself when the
command or prompt is ready.

## Alerts and reconnecting

Open **Sessions → Settings → Notifications** on the mobile device and choose **Turn on**.
On iPhone or iPad, add con to the Home Screen and open it there before enabling
notifications. The browser asks for permission.
[WebKit Home Screen notifications](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/).

Alerts can report terminal attention and supported agent status changes.
Tapping a notice opens its terminal after authentication. A phone already
viewing the live terminal receives the update there.

Workspace approvals last up to 12 hours from pairing. After restarting con,
choose **Start Mobile Access** to let previously approved devices reconnect.
Enable **Reconnect on Launch** if you want con to do that automatically while
an approval is still valid. Pair again when the approval expires or when you
change the Access application.

Use **Mobile Devices… → Revoke access** on the desktop to disconnect a single
device. **Stop Mobile Access** closes the listener and revokes all devices.

If Access keeps returning to sign-in, check that the public hostname, team and
AUD belong to the same Access application. If the hostname loads an origin
error, check that con has started Mobile Access and that its local port matches
the Tunnel route.
