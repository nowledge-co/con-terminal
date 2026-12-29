# Unsupported tags could enter production release workflows

While preparing #671 we found that every desktop publisher and Flatpak
accepted any tag starting with v. Only beta and dev suffixes had special
handling. An RC would take the stable branch in the build scripts even
though finalization rejects it. Flatpak publishes independently. We found
this before issuing an RC and did not exercise it on a public tag.

Limit tag pushes to the three supported formats. Validate manual Flatpak
tag runs before building and use the same resolved channel for build and
publication. Exercise rejection as well as successful tag routing in policy
tests. Keep RC tags disabled until a separate staging path can be rehearsed
without changing live installers, feeds or stores.
