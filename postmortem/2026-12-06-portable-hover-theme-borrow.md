# Portable hover card build failure

Beta.205 failed to compile on Windows, Linux and Flatpak. The rail hover card retained a theme reference across construction of its content, which takes a mutable application context. macOS refreshed that reference afterwards under a platform guard. Width measurement used the refreshed theme on macOS and the conflicting earlier borrow elsewhere.

Refresh the theme reference after constructing the content on every platform. Only the native edge drawing needs a macOS guard. A successful macOS sidebar test cannot establish that the portable render path compiles; use the Windows and Linux build results for that check.
