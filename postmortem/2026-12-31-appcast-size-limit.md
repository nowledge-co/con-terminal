# Prevent oversized update feeds

The 1.0 review found that the publisher retained twenty appcast items
without considering their combined encoded size. Both channel previews
and portable updates stop reading at 2 MiB. Long notes, escaping and
multibyte text can cross that limit with fewer than twenty entries.
No outage was observed.

Serialize each merged feed during draft preflight and again against the
latest remote history on retry. Remove the oldest complete item until it
fits, preserving the newest version and its notes. Reject the release if
even the newest item cannot fit. Write exactly the bytes that passed the
size and XML checks.

Test boundaries with multibyte and escaped notes, including a late retry.
An oversized newest item must leave the draft private and Pages untouched.
