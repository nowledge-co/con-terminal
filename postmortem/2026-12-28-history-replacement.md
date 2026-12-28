# Preserve con history on failed reads

The 1.0 review found an unsafe recovery path. The app can start with
empty in-memory history after a read error. The next save previously
truncated history.json even if the original could still be recovered.

Validate existing history before replacement and use the private synced
atomic writer. Refuse to replace unreadable or invalid data. This protects
the original but does not merge concurrent processes or provide backups.
If the file is damaged, quit con and preserve a copy before repairing it.
This file belongs to con and is separate from shell history.

A temporary-directory test exercises first save, replacement, private Unix
permissions and preservation of invalid JSON and invalid UTF-8. Keep a
distinction between missing and unreadable state in future storage changes.
