# Dictation revisions in agent prompts

Live terminal input forwarded ordinary text immediately and cleared the
textarea. Compose retained the editable document, but tapping an agent prompt
still selected live input. A keyboard that rewrites earlier words between
composition sessions lost the document it expected to edit. Some deletes
also arrived as non-cancelable events without a corresponding terminal key.

Keep a native editable run at the cursor for recognized iOS agent sessions.
Read its final value on Return or a terminal shortcut. Never guess a final
transcript from silence, deduplicate repeated language, or synthesize remote
deletions. Shell input and explicit Live keys remain immediate.

Exercise real textarea deletion between input events and inspect outgoing
packets. Simulated edits cannot establish a specific keyboard extension's
event order on a physical phone.
