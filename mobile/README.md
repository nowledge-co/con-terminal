# Mobile companions

The desktop serves con’s mobile UI and matching Ghostty WASM engine. The iOS and Android apps present the terminal in their own window using WebKit and Android WebView. Pairing cookies stay in each app’s persistent website storage. After upgrading from the browser-based companion, open a new invitation from the desktop if prompted.

On iOS, swipe in from the left edge to return to Desktops, or choose **Switch desktop** in mobile Settings on a supported desktop build. On Android, use system Back. For Android browser push notifications, choose **Open in browser for web notifications** on the Desktops screen and pair that browser if needed. Existing browser grants remain available there.

On iPhone or iPad, scan the desktop QR code or paste the invitation. On Android, choose **Scan pairing code**, or paste or share the invitation and tap **Connect**. For native iOS alerts, open a paired desktop in the companion and choose **Settings → Notifications → Turn on**. Confirm the desktop in the app and allow notifications. con verifies this phone through Apple before saving its delivery permission on that desktop. Tapping an activity alert opens the corresponding terminal after authentication. Turn alerts off in the same desktop settings or revoke the phone from con. Home Screen installations can use Web Push independently.

## Build

- **iOS / iPadOS** — With Xcode 27 or later and XcodeGen, run `cd mobile/ios && xcodegen generate && open ConMobile.xcodeproj`. Select an iOS 17 or newer simulator. For an unsigned device archive use the command in the Mobile companions workflow with `archive`.
- **Android** — With JDK 17, Android SDK 36 and Gradle 8.14.3, run `gradle -p mobile/android :app:assembleDebug`. Install `mobile/android/app/build/outputs/apk/debug/app-debug.apk` on Android 9 or newer. The development package ID ends in `.debug` and uses the development signer. It keeps the production update prompt hidden. To exercise the verifier and install a two-build upgrade, set `ANDROID_SERIAL` to a clean emulator and run `mobile/scripts/test-android-update.sh`.

## Release automation

| Release | How to start it |
| --- | --- |
| Stable | After desktop publication, CI compares the native apps, packaging scripts and bundled assets with the latest successful joint delivery. Changed inputs ship to both platforms with the Stable version. Desktop-served UI changes alone need no store upload. |
| Desktop beta and both companions | Publish the desktop beta as usual. After validation the finalizer uses the same commit and marketing version for both stores. |
| Desktop only | Before pushing the release tag, push a permanent `desktop-only-<tag>` marker at the same commit, for example `desktop-only-v0.1.0-beta.252`. A mismatched marker fails the companion step. |
| Mobile only | Dispatch **Mobile companions** on main. Choose **both**, **android** or **testflight**. Supply a numeric marketing version and include update notes for Android. Desktop feeds stay unchanged. |
| Verification only | Choose **verify**. No number is reserved and nothing is published. |

After beta.251, CI reserves a shared Android and TestFlight build number
in an annotated `companion-build-N` tag. Keep these tags even if signing
fails. The subject identifies the desktop tag or standalone workflow run.
Retry the original run to reuse its number. A new dispatch reserves a new
number. Omit the former `build` input from dispatch scripts.

Use the workflows for all uploads. The allocator sees Android release tags
and CI reservations, not uploads made directly to Apple. Finish or cancel
older publications before starting a new one to keep delivery in order.
Existing beta tags through beta.251 retain their original numbers on retry.
Dev and RC tags do not publish companions. A successful Android publication
and TestFlight submission together create a permanent `companions-delivered-N`
tag on the source commit. A reservation or a single-platform upload does not
advance this baseline. Apple may still need to approve the external build.
For a mobile-only release, enter the current marketing version explicitly.

## Android distribution

The **Mobile companions** workflow on main has an **android** dispatch. Supply the user-facing version and short update notes. Keep the same production keystore for all releases. Configure the protected `mobile-android` environment with `CON_ANDROID_KEYSTORE_BASE64`, `CON_ANDROID_STORE_PASSWORD`, `CON_ANDROID_KEY_ALIAS` and `CON_ANDROID_KEY_PASSWORD`. Back up the keystore outside GitHub.

The workflow publishes a signed APK in the independent `android-build-N` GitHub release and confirms its published digest before updating `mobile/android.json` on gh-pages. Desktop Latest and the Android feed advance independently. If publication stops after the APK is uploaded, rerun the failed job. It reuses the existing asset from the same tagged commit and verifies the digest before updating the feed.

The app checks when it enters the foreground, including inside a terminal. Automatic checks are spaced by one hour after success and five minutes after a failed attempt. To check immediately, choose **Settings → Check for updates** inside a terminal or **Check for updates** in Desktops. **Later** postpones automatic prompts for the offered build for six hours. The prompt includes the build number. Download and installation require user action. Before handing off to the Android installer, the app verifies the length, SHA-256, package ID, version name, increasing version code and installed signing certificate. Devices with managed installation restrictions can continue using the web client.

## TestFlight

Register `co.nowledge.terminal.mobile` on the intended Apple Developer team and create its iOS App Store Connect record. Configure the `mobile-testflight` environment with the team ID variable `APPLE_TEAM_ID` and secrets `ASC_KEY_ID`, `ASC_ISSUER_ID` and `ASC_API_KEY_BASE64`. Keep the matching distribution identity and app-specific profile in the same environment as `IOS_DISTRIBUTION_P12` (base64), `IOS_DISTRIBUTION_PASSWORD` and `IOS_DISTRIBUTION_PROFILE` (base64). The profile must include the production push entitlement. The runner signs with this identity and uses the App Store Connect key for upload. Complete Apple's required account agreements using the account holder's login.

Dispatch **Mobile companions → testflight** on main with a numeric marketing version such as `1.0.5`. The job archives, signs and uploads a build eligible for internal and external testing. After Apple processes the upload, a separate job adds the build to the public-link-enabled **Public Beta** group, supplies What to Test when needed, enables automatic tester notifications, and submits it to TestFlight App Review. Apple controls when the approved build becomes available to external testers. The App Store Connect key must have permission to manage builds, beta groups, and beta review submissions. The distribution job allows up to 110 minutes for processing and external availability, including the period when a build is listed as valid but Apple still returns a build-specific 404 for group assignment. It rechecks membership and review state before repeating either write. If the job exhausts its retry budget, rerun the failed job with the same build number. Distribution credentials are scoped to the respective release environments.

[Desktop setup and pairing](../docs/mobile-access.md) · [Android system updates](https://developer.android.com/reference/android/content/pm/PackageInstaller) · [Apple TestFlight](https://developer.apple.com/testflight/)

### Verify iOS delivery

Both iOS jobs use GitHub’s hosted `xcode-27` image. Before export,
`python3 mobile/scripts/check-ios-archive.py /path/to/con.xcarchive`
checks the archived device SDK, bundle ID, minimum OS and device families.

With the same App Store Connect environment as the distribution job, run
`MOBILE_VERSION=0.1.0 BUILD_NUMBER=252 ruby mobile/scripts/distribute-testflight.rb --available`
from the repository root, replacing the version and build as needed. This
read-only check succeeds only for a valid, unexpired build in the public
group with active external testing. The upload probe and a successful review
submission do not establish that testers can install the build.
