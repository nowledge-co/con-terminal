# Android updates were easy to miss

The APK feed and signature verifier already worked. The automatic check ran
only when creating the Desktops activity. Returning to an open terminal never
ran it, and choosing Later suppressed that build indefinitely. The prompt
usually showed the unchanged marketing version.

Both activities now share the native update flow, which checks on foreground
entry with a throttle. Replies that arrive while an activity is paused wait
until it returns. Later is a timed snooze and the offer includes the build
number. Users can launch the same flow from Settings in an active terminal.
Android adds that entry to the paired page, so the companion can ship the fix
without a desktop build. Download, signer verification and installer approval
remain in the native app.

Mobile-only distribution should verify the APK is available and the feed points
to the new build. A successful desktop release alone does not prove that.
