// Noninteractive driver for a disposable test bundle. Never linked into con.
#import <AppKit/AppKit.h>
#import <Sparkle/Sparkle.h>

@interface Probe : NSObject <SPUUserDriver, NSApplicationDelegate>
@property(strong) SPUUpdater *updater;
@end

@implementation Probe
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
  NSBundle *bundle = NSBundle.mainBundle;
  if (![bundle.bundleIdentifier hasPrefix:@"co.nowledge.con.patch-test."])
    exit(2);
  NSString *version = bundle.infoDictionary[@"CFBundleShortVersionString"];
  NSString *path = [bundle.bundlePath.stringByDeletingLastPathComponent
      stringByAppendingPathComponent:@"started"];
  [version writeToFile:path
            atomically:YES
              encoding:NSUTF8StringEncoding
                 error:nil];
  if ([version isEqual:@"1.0.1"]) {
    if ([bundle.infoDictionary[@"FailLaunch"] boolValue]) {
      [@"failed" writeToFile:path
                  atomically:YES
                    encoding:NSUTF8StringEncoding
                       error:nil];
      exit(12);
    }
    exit(0);
  }
  if ([NSUserDefaults.standardUserDefaults boolForKey:@"CheckRestored"])
    exit(0);
  self.updater = [[SPUUpdater alloc] initWithHostBundle:bundle
                                      applicationBundle:bundle
                                             userDriver:self
                                               delegate:nil];
  NSError *error = nil;
  if (![self.updater startUpdater:&error]) {
    NSLog(@"%@", error);
    exit(3);
  }
  [self.updater checkForUpdates];
}
- (void)showUpdateFoundWithAppcastItem:(SUAppcastItem *)item
                                 state:(SPUUserUpdateState *)state
                                 reply:(void (^)(SPUUserUpdateChoice))reply {
  if (![item.displayVersionString isEqual:@"1.0.1"] ||
      ![item.fileURL.host isEqual:@"127.0.0.1"])
    exit(4);
  if ([NSUserDefaults.standardUserDefaults boolForKey:@"Decline"]) {
    reply(SPUUserUpdateChoiceDismiss);
    exit(10);
  }
  reply(SPUUserUpdateChoiceInstall);
}
- (void)showReadyToInstallAndRelaunch:(void (^)(SPUUserUpdateChoice))reply {
  reply(SPUUserUpdateChoiceInstall);
}
- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))ack {
  NSLog(@"%@", error.localizedDescription);
  for (; error; error = error.userInfo[NSUnderlyingErrorKey]) {
    if ([error.domain isEqual:SUSparkleErrorDomain] &&
        (error.code == SUSignatureError || error.code == SUValidationError))
      exit(11);
  }
  exit(5);
}
- (void)showUpdatePermissionRequest:(SPUUpdatePermissionRequest *)request
                              reply:(void (^)(SUUpdatePermissionResponse *))
                                        reply {
  exit(6);
}
- (void)showUpdateNotFoundWithError:(NSError *)error
                    acknowledgement:(void (^)(void))ack {
  NSLog(@"%@", error);
  exit(7);
}
- (void)showUserInitiatedUpdateCheckWithCancellation:(void (^)(void))cancel {
}
- (void)showDownloadInitiatedWithCancellation:(void (^)(void))cancel {
}
- (void)showDownloadDidReceiveExpectedContentLength:(uint64_t)length {
}
- (void)showDownloadDidReceiveDataOfLength:(uint64_t)length {
}
- (void)showDownloadDidStartExtractingUpdate {
}
- (void)showExtractionReceivedProgress:(double)progress {
}
- (void)showUpdateReleaseNotesWithDownloadData:(SPUDownloadData *)data {
}
- (void)showUpdateReleaseNotesFailedToDownloadWithError:(NSError *)error {
}
- (void)showInstallingUpdateWithApplicationTerminated:(BOOL)terminated
                          retryTerminatingApplication:(void (^)(void))retry {
}
- (void)showUpdateInstalledAndRelaunched:(BOOL)relaunched
                         acknowledgement:(void (^)(void))ack {
  ack();
}
- (void)dismissUpdateInstallation {
}
@end

int main(void) {
  @autoreleasepool {
    NSApplication *app = NSApplication.sharedApplication;
    Probe *driver = [Probe new];
    app.delegate = driver;
    [app run];
    (void)driver.updater;
  }
  return 0;
}
