# Native launcher ownership across macOS channels

Automatic startup generated shell scripts and Claude hooks with absolute
paths to the bundled CLI. Opening another build could replace those paths
while an earlier terminal still had the common directory on PATH.

Standard macOS bundles now select separate directories for automatic
integration. The app and its companion resolve the same directory from their
bundle location. Skip the other generated launchers during native executable
lookup, including when a shell startup file already added a legacy launcher.
Keep explicit installation and the historic beta.167 recovery source in place.

Exercise two bundles in the same isolated home and check both sets of scripts
after preparation. Treat generated files containing executable paths as
installation resources even when user preferences are shared.
