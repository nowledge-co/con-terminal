# A green rebuild could leave stale docs (#409)

The public changelog once lagged the repository after nearby merges. The
workflow treated hook acceptance as completion, and the website fetched
individual inputs from a moving branch. There was no revision record to
distinguish an old deployment from stale content at the edge. The original
deployment ordering remains unknown.

The website pins remote inputs and rechecks the ref before finishing. The
terminal workflow queues rebuilds and verifies the published revision, source
files and Markdown mirrors. A second read rejects deployment changes during
verification. The tests include stale CDN bytes and missing routes. Keep
release feeds and application publication independent of this check.
