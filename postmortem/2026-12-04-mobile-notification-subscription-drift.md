# Mobile notification subscription drift

An Android browser can invalidate a push subscription when notification
permission is cleared. The paired desktop can still have the previous
record. In this state, con previously displayed Turn off as if this browser
could receive notifications. Changing the server application key can also
leave a different subscription in the browser.

The notification switch now reflects both the browser subscription and the
desktop registration. A stale subscription with a different application key
is released. The user can turn notifications on again with the new key.
A denied browser permission shows the setting that needs to be changed.
Opening a notification now dismisses the mobile session list so the target
terminal is visible immediately.

The isolated Android test changed the browser permission, verified that the
old delivery was expired, opted in again, and received a new notification
through the actual push provider. Tapping the system notification opened the
expected terminal with the session list closed. No terminal text was sent.
