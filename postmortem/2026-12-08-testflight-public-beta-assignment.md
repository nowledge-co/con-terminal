# TestFlight Public Beta assignment failed after processing

The iOS build for beta.212 uploaded successfully and App Store Connect listed
it as VALID. The request to add that build to Public Beta returned a 404
identifying the build as missing. Rerunning only the distribution job later
added the same build and submitted it for Apple review. This is consistent
with a delay between build visibility and group assignment.

The distribution script now retries group assignment up to six times, with
20 seconds between attempts, when Apple returns that specific missing-build
error for the build being assigned. Other errors still surface immediately.
The retry neither rebuilds nor reuploads the app.
