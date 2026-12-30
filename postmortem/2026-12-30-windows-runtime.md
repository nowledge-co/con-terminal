# Windows installed successfully but could not start

A fresh x64 Windows machine verified and unpacked beta.255, then the loader
reported a missing VCRUNTIME140.dll. The installer had already printed success.

Both shipped executables imported the dynamic Visual C++ runtime. Build hosts
with Visual Studio could satisfy the import. The ZIP and the two-file updater
provided no runtime, and Start-Process returned before initialization finished.

Build application and CLI with the static CRT for the explicit MSVC target.
Inspect both PE import tables before packaging. Report observed startup
failures and give users of older builds the official runtime link. A short
observation period cannot certify that the UI is ready.

Keep the shipped pair self-contained with respect to the VC redistributable.
Inspect linked binaries even when all tests on a provisioned runner pass.
