# A replacement could exit before opening a window

An isolated signed fixture reproduced a failure after process creation. The
replacement acquired the installation lock, checked for pending updates and
exited with status 42. The previous application never returned.

The portable helper treated process creation as its last check. Once it exited,
startup cleanup could remove the only recovery copies. Cleanup could also
proceed if opening the helper lock failed.

The detached helper now protects both originals while observing the replacement
for up to three seconds. A confirmed abnormal exit takes the existing exclusive
rollback path and relaunches the old pair once. A clean quit or handoff,
unobservable process or later crash cannot trigger replacement. A competing
instance still blocks recovery and leaves the journal intact.

Keep testing process creation and initial execution separately. The native
fixture checks the relaunched executable and both files across routine updates
and channel changes. The observation interval cannot prove GUI readiness.
