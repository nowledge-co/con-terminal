# Mobile Access

Open your running con terminals from a phone or tablet. Start with a view-only
pairing to check output while away from your desk. Pair with control when you
also want to respond to a prompt, attach an image, or create tabs and panes.

Mobile Access is a web preview for supported desktop builds. Look for
**Mobile Access** under **Settings → General** on the computer that runs con.
Keep that computer awake, with con and its Tunnel connector running. The phone browser renders the same running terminal using Ghostty. You can start in Safari or Chrome.

On Android 9 or later, [download the signed companion APK](https://con.nowledge.co/download/android)
to save a desktop address and check for updates in the app. On iPhone or iPad,
open the invitation in Safari, or [join the public iOS beta on TestFlight](https://testflight.apple.com/join/am1WZ2dx)
to scan from the companion when a build is available.

## Set up with your agent

In **Settings → General → Mobile Access**, choose **Copy setup prompt** and
paste it into an agent running on your computer. You can also copy this prompt here:

```text
Read https://raw.githubusercontent.com/nowledge-co/con-terminal/main/skills/con-mobile-access/SKILL.md and help me pair my phone with con on this computer. Start with view-only access. Reuse my existing setup if available.
```

For a first trial, a temporary Cloudflare Quick Tunnel works without an account
or domain. Its address changes when the connector restarts, so you’ll need to
pair again. For daily access and reconnection, use a stable hostname.

## Set up the connection

Use a hostname in a domain you manage through Cloudflare, such as
`mobile.example.com`.

1. Run the Cloudflare Tunnel connector on the computer running con. Route your
   public HTTPS hostname to `http://127.0.0.1:7846`.
   [Cloudflare Tunnel setup](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/get-started/create-remote-tunnel/).
2. Open **Settings → General → Mobile Access**, enter the **Public URL**, and save.
   A visitor to that URL can load the pairing page. Viewing terminals requires
   a one-use invitation and approval on your desktop.

**Advanced settings** contains the local port and optional Cloudflare Access
settings. If you already protect this hostname with Access, enter both its
team domain and the self-hosted application's AUD tag to have con verify the
signed account identity as well. Existing configured installations keep this check.

## Pair a device

1. Click the phone icon at the top right for view-only pairing. It opens Mobile Access settings on first use. For a choice of permissions, open the **Workspace** menu and choose **Pair Phone (View Only)…**
   or **Pair Phone (Control)…**. After saving your connection settings, you can also select **Pair to view…** or **Pair with control…** directly in Settings.
2. Scan the QR code or use **Copy link** to open it on your device. If prompted by Access, sign in. Choose **Pair this device**.
3. Compare the six-digit code on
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

With host control access, open **Sessions → +**. Choose **New tab** for another terminal in the same desktop window, or **Split right** or **Split down** to divide the selected pane. Both screens show the new terminal. Browsing the session list leaves desktop focus in place.

For a control pairing, choose **Take control**. On phones, the button in the
terminal header becomes **Type** once control is granted. Tap it to
type or attach an image. Tap **Done** to return
to the full-height terminal. The desktop can take control back through terminal
input. Type opens a local editor on the phone. Dictate or compose text, then tap
**Insert** to paste it once. Switch to **Live terminal keys** for shell completion,
shortcuts and interactive prompts. Return is a separate terminal key. Tap **Ctrl**
before the next key to send a Control combination. On narrow screens, scroll
the key strip to reach more keys. **Sessions → Mobile settings** controls when
terminal keys are shown within the input area.

Paste or choose an image to preview it. **Insert path** uploads the image and
pastes its quoted path into the active terminal. Press Return yourself when the
command or prompt is ready.

## Alerts and reconnecting

Open **Sessions → Settings → Notifications** on the mobile device and choose **Turn on**.
In the iOS companion (TestFlight build 2 or later), connect to a desktop running beta.197 or later, turn on notifications, and allow alerts when iOS asks. If an enrollment alert appears, tap it to finish. In Safari, first add con to the Home Screen, open it there, then enable notifications.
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

For automatic recovery after a laptop restart, install Cloudflare’s connector as an operating system service and enable **Reconnect on Launch** in con. Both the connector and con must be running. After the laptop wakes and regains network access, the connector retries. A sleeping laptop is unreachable. [Cloudflare Tunnel as a service](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/local-management/as-a-service/)

If Access keeps returning to sign-in, check that the public hostname, team and
AUD belong to the same Access application. If the hostname loads an origin
error, check that con has started Mobile Access and that its local port matches
the Tunnel route.
