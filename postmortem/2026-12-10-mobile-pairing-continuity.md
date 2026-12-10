# Mobile pairing continuity

After a desktop restart, an iPhone showed Pairing required even though the
desktop still had unexpired grants and automatic startup was enabled. The
existing restart fixture passed with the original cookie. The incident did
not establish which response or cookie state the phone received.

A fixed expiry made active devices age out. The native companion held no
fallback when its web cookie was absent. Workspace auth errors also conflated
upstream sign-in and a missing device authorization.

Successful workspace authentication renews a persistent host grant at most
daily. The desktop persists the new deadline before renewing the cookie.
iOS keeps a host-scoped, device-local copy of its own HttpOnly cookie in
Keychain and restores it before opening an embedded page. Forget removes the
copy and the web cookie. Desktop revocation remains authoritative.

Verify renewal across desktop restart and a fresh iOS cookie store. Test
foreign hosts, revocation and upstream errors independently.
