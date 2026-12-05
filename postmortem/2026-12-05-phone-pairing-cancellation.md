# A canceled phone request could remain on the desktop

Canceling on the phone stopped its polling loop. The desktop could still show the six digits and offer approval until the invitation expired. The two screens disagreed about whether a decision was still pending.

The phone had discarded the browser proof without notifying the authority that owned the invitation. The fix sends the invitation and the same browser proof to the origin on cancellation. The origin withdraws a pending claim only for its claimant. If cancellation arrives before the first claim, it consumes the invitation so a delayed submit cannot reopen it. Device grants already issued have their own revocation flow.

The origin tests exercise both request orders, repeated cancellation and a mismatched proof. The browser tests cover an interrupted poll, cancel, and a new invitation opened in the same tab. An isolated HTTPS run also compared the digits on both sides, canceled one invitation, and approved a fresh invitation through the actual origin.

A phone can lose connectivity during cancellation. The desktop therefore still expires invitations independently, and the mobile UI never reports that an offline cancellation reached the computer.
