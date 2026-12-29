# Mobile Access

Open the terminals already running on your computer from a phone or tablet.
Keep the computer awake with con and its tunnel running.

![Codex drafts release notes beside Claude Code on desktop. The phone shows the same Codex terminal, with both devices in dark mode.](images/mobile-access-agents.webp)

## Pair a device

1. **On your computer**, click the phone icon in con’s title bar. If this is your first time, [set up the connection](#set-up-with-your-agent), then return here.
2. **On your phone**, choose **Scan pairing code** inside the con app, or scan with the system camera to open the browser invitation. You can also choose **Copy link** on the computer and open that private link in your phone’s browser. If your hostname uses Cloudflare Access, sign in.
3. **With both devices in front of you**, request pairing on the phone. Compare the six digits on both screens, then approve on the computer if they match. The digits are for comparison only; you do not type them anywhere.

The phone shortcut starts a **View and control** invitation. To share read-only
access, choose **Switch to view only** before scanning the new QR code. Once
approved for control, select a terminal on the phone and tap the keyboard icon or the live terminal when you want to type.

The QR code is valid for ten minutes. If it expires, choose **New invitation** in the same window and scan again. The new code keeps your selected access. To remove a phone
that you already approved, choose **Mobile Devices…** in the command palette.

### Browser or companion

To use the web app, scan the **pairing QR code** from con with your phone’s
camera. Safari on iPhone and iPad and Chrome on Android can open the invitation
directly.

For a native app, choose **iPhone & iPad** or **Android** under **Get the app**
in the desktop invitation or **Settings → Mobile**. Scan the **download QR code** with the phone where
you want to install the app. Once installed, return to the desktop invitation
and choose **Scan pairing code** inside the app. The download link is public; keep the pairing invitation private.

For a saved desktop shortcut on Android 9 or later, [download the signed companion APK](https://con.nowledge.co/download/android).
On iPhone or iPad, [check the public TestFlight invitation](https://testflight.apple.com/join/am1WZ2dx).
If TestFlight is closed to new testers, scan with Camera and continue in Safari.

## Set up with your agent

In **Settings → Mobile** (under **General** in earlier versions), choose **Copy setup prompt** and
paste it into an agent running on your computer. You can also copy this prompt here:

```text
Read https://raw.githubusercontent.com/nowledge-co/con-terminal/main/skills/con-mobile-access/SKILL.md and help me pair my phone with con on this computer. Use view and control for this phone. Reuse my existing setup if available.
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
2. In **Settings → Mobile**, open **Connection settings**, enter the **Public URL**, and save.
   A visitor to that URL can load the pairing page. Viewing terminals requires
   a one-use invitation and approval on your desktop.

**Advanced settings** contains the local port and optional Cloudflare Access
settings. If you already protect this hostname with Access, enter both its
team domain and the self-hosted application's AUD tag to have con verify the
signed account identity as well. Existing configured installations keep this check.

## Work from your phone

Open **Sessions** to find terminals grouped by their desktop window and tab.
The second line shows the directory reported by that terminal when available.
Long paths keep the project end visible. A shell named after its directory
shows the parent path beneath it. Custom tab names label groups in Sessions.

For a tab with multiple panes, choose **Preview panes** to see a snapshot of
each pane and open a terminal. Other terminals stacked in the same pane are
listed below its preview.
Swipe vertically with one or two fingers. When a running program handles mouse
input, con sends it wheel events. In a shell, the same gesture reads local
history. The history scrollbar appears at the edge while you scroll. Drag it
to move through the buffer, or choose **Back to live** to return to the running
terminal. Programs that use keyboard navigation keep their own keys. **Fit terminal width** changes how the grid is drawn on the phone
and keeps the desktop terminal size. Hold one finger on a terminal word to open
the visible text with that word selected. Adjust the selection and tap **Copy
selection**, or choose **Select text** from the terminal menu to copy the whole
visible screen. Tap **Done** to return to the terminal.
On phones, open **•••** for both actions. The terminal uses bundled OpenMono
Nerd. **Sessions → Mobile settings → Appearance** follows the device by default,
with **Paper Light** in light mode and **Flexoki Dark** in dark mode. Choose
either theme to keep it throughout the day, or choose **Desktop terminal**
to see the host palette. The picker previews con’s built-in themes with a short terminal sample. Your choice applies immediately and is remembered on this device. Programs retain their explicit RGB colors in each mode.

With host control access, open **Sessions → +**. Choose **New tab** for another terminal in the same desktop window, or **Split right** or **Split down** to divide the selected pane. Both screens show the new terminal. Browsing the session list leaves desktop focus in place.

With control permission, tap the keyboard icon or the live input line.
The keyboard opens and con requests control in the same gesture. Type
directly into the terminal. Tap the keyboard icon again to dismiss it. The sidebar icon opens Sessions. In wide landscape on iPad and on unfolded
phones with two side-by-side segments, the same icon shows or hides the sidebar.
The split-pane icon opens previews. The selected pane
fills the available width by default. Terminal options let you switch back to
actual size. The desktop can take control back through terminal
input.

While typing, the row above the keyboard has **Paste**, **Ctrl**, **Esc**, **Tab**,
arrows and **↵**. Tap **Ctrl** once before the next key, or tap it again to
cancel. On narrow screens, swipe the keys sideways. To hide the row by default,
choose **Settings → Terminal keys → On demand**. Return then moves to the toolbar.

Tap the clipboard at the left of the key row to paste without pressing Return.
In Inline mode, pasted text stays editable at the cursor. In Live keys mode,
a single line goes straight to the terminal. Text containing tabs or line
breaks opens in Compose for review. Images open in the attachment preview.
If your browser blocks clipboard access, touch and hold in Compose and
choose **Paste**. The shortcut reads the clipboard only when tapped.

**Settings → Keyboard input** defaults to **Auto**. On iPhone and iPad,
recognized agent sessions such as Claude Code and Codex use **Inline**.
Dictate directly at the terminal cursor. Your keyboard can revise earlier
words locally until you press Return. Return sends the text followed by Enter.
Terminal shortcuts also commit pending text before sending the key.
Use **Live keys** for immediate keystrokes, including interactive menus or
slash-command completion. Shells use live keys by default. Select **Inline**
to enable local editing on other devices or when an agent isn't recognized.

Tap the pencil for **Compose or dictate**. Edits stay on your device until
you tap **Insert**. Return in the editor adds a newline. Tap the keyboard
inside the editor to resume direct typing. A dot on the pencil marks an
unfinished draft. You can also open Compose from **Terminal options**.

If con retains unsent text, a dot appears on **Terminal options**. Open
**Saved input** to review it. **Edit in Compose** adds it to your local
draft without sending it to the terminal.

If you dictate often, select **Settings → Keyboard input → Compose**. Tapping
the terminal input line or keyboard button then opens the editable composer.
Start your keyboard’s dictation there. Review or edit the whole draft, then tap **Insert** once the text is ready. To submit the inserted text, tap **↵** separately.

Paste an image or choose one in Compose to preview it. **Insert path** uploads the image and
pastes its quoted path into the active terminal. Press Return yourself when the
command or prompt is ready.

## Connection or input problems

| Symptom | First check |
| --- | --- |
| The desktop is saved but stays offline | Wake the computer. Confirm con and the tunnel are running, then [check the public URL](#alerts-and-reconnecting) before pairing again. |
| The screen updates but typing does nothing | Check the device’s control permission on the desktop. Viewers can read output without sending keys. |
| The keyboard rewrites a phrase while you speak | Open **Compose or dictate** and review the text locally before tapping **Insert**. |
| The desktop is wide and the text looks small | Turn off **Fit terminal width** or widen the view. Fitting changes the display scale and preserves the desktop grid. |
| Scrolling moves a program rather than the shell history | Programs that capture the mouse receive wheel input. Use the program’s own history controls. |

If the connection drops just as you submit a command, check the live terminal
before sending it again. A missing acknowledgment can leave the outcome unclear.

When reporting a problem, include both build numbers, app or browser, and
whether it followed a wake, network change, rotation or fold. Use a sample
command and keep pairing codes, private output and host addresses out of the report.

## Alerts and reconnecting

The iOS and Android apps retry temporary gateway and network failures while
the connection screen stays open in the foreground. You can also choose
**Try again** immediately. Reconnecting uses the existing pairing.

On the desktop, open **Mobile Access → Connection settings → Check public URL**.
This checks whether the configured HTTPS address responds as con independently
of the local service indicator. If Cloudflare Access requires sign-in, verify
the route from a signed-in phone. The check does not sign in for you.

Open **Sessions → Settings → Notifications** on the mobile device and choose **Turn on**.
In the iOS companion (TestFlight build 2 or later), connect to a desktop running beta.197 or later, turn on notifications, and allow alerts when iOS asks. If an enrollment alert appears, tap it to finish. In Safari, first add con to the Home Screen, open it there, then enable notifications.
[WebKit Home Screen notifications](https://webkit.org/blog/13878/web-push-for-web-apps-on-ios-and-ipados/).

On Android, the integrated terminal uses app-specific storage. To receive browser push notifications, open the saved desktop in your browser from the Desktops screen and enable notifications there.

Alerts can report terminal attention and supported agent status changes.
Tapping a notice opens its terminal after authentication. A phone already
viewing the live terminal receives the update there.

## Manage paired devices

Workspace approvals expire after 30 days of inactivity. Changing the Access
application also requires a new pairing.

| Action | What happens |
| --- | --- |
| Quit con | The listener closes. Valid approvals survive, including each device’s view or control permission. Choose **Start Mobile Access** after restarting, or enable **Reconnect on Launch**. |
| **Mobile Devices… → Revoke access** | Disconnects just that device. It needs fresh approval to connect again. Other devices stay connected. |
| **Stop Mobile Access** | Closes the listener, cancels pending pairing and revokes all devices. Starting again requires pairing. |
| **Desktops → Forget desktop** on iOS | Removes the saved address and local alerts. To revoke access, use the desktop controls above. |

## Connector lifecycle

Mobile Access is off at startup by default. Opening Settings leaves it off. con does not install or start `cloudflared`. For an occasional connection, run the connector for the session and stop it when finished.

For an always-available connection after a laptop restart, you can explicitly install the connector as an operating system service and enable **Reconnect on Launch** in con. An installed service follows its own startup settings, even when con is closed. Both the connector and con must be running. After the laptop wakes and regains network access, the connector retries. A sleeping laptop is unreachable. [Cloudflare Tunnel as a service](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/local-management/as-a-service/)

If Access keeps returning to sign-in, check that the public hostname, team and
AUD belong to the same Access application. If the hostname loads an origin
error in a browser, or the mobile app shows **Desktop unavailable**, check that
con has started Mobile Access and that its local port matches the Tunnel route.
Then choose **Try again** in the app. The companion keeps the saved desktop and
pairing while the origin is unavailable.

For an always-running connector, keep the normal log level at `info` or
`warn`. If you need persistent logs, prefer cloudflared's rotating
`--log-directory` to an unbounded stdout/stderr redirect. Use debug logging
only for a short diagnostic capture because it can record HTTP headers.
[Cloudflare Tunnel observability](https://developers.cloudflare.com/tunnel/observability/)
