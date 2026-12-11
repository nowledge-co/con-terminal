# TestFlight Public Beta propagation

Builds 224 and 225 uploaded successfully and became visible with a VALID
processing state. App Store Connect still returned a build-specific 404 when
the release job tried to add each to Public Beta. The assignment loop exhausted
its two-minute retry window. Rerunning the failed distribution job later worked
with the same uploaded binary.

Public Beta distribution now reconciles processing, group membership, and
review submission under one bounded deadline. Before retrying an ambiguous
write, it reads membership or review state again. Permission failures and a
missing group still surface immediately. The distribution job uses Linux
because it only calls the App Store Connect API. The signed upload uses macOS.

Treat upload processing and eligibility for external testing as separate Apple
states. CI verifies the build reached the public group and was submitted for
review or was already in the review or testing path.
