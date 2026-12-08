# Mobile pairing expired overnight

Opening a workspace the day after pairing could ask for approval again.
The desktop grant expired after 12 hours, and the browser cookie used
the same lifetime. Saving the desktop address and persisting the grant
across a restart did not extend either deadline.

New workspace approvals last 30 days. The host and browser use the
same duration. Revocation, origin and identity binding, and the ten-minute
invitation expiry still apply. Pair once on the updated desktop to
replace an approval issued under the old lifetime.

The restart regression covers a grant issued the previous day and
checks that the server issues a 30-day cookie. It also checks that a
different account cannot use the cookie and a revoked grant stays revoked.
