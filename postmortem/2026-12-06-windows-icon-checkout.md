# Windows checkout of beta.203

Git for Windows rejected the Apple icon document before Cargo ran. Windows
reserves CON even when it is a directory with an extension. Rename the document
to TerminalIcon.icon and update the Apple build settings and export script.
The metadata tests now inspect tracked paths, including platform-specific assets.
