# Empty appcast publication dates

All five beta.254 feeds had empty publication dates. The shell computed
a default timestamp but did not export it to the XML generator. That process
fell back to an empty string. Explicit environment values were unaffected.

Export the defaults, use English day and month abbreviations independent of
locale, and exercise the script in a minimal environment. The test parses the
result and checks UTC. Keep historical items intact and check the next live
release after promotion. The build counter remains the ordering key.
