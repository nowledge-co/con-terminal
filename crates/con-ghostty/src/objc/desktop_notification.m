#import <Foundation/Foundation.h>
#import <UserNotifications/UserNotifications.h>
#include <stdbool.h>

typedef void (*ConNotificationHandler)(const unsigned char *);
static NSString *const ConSurfaceKey = @"con.surface";

@interface ConNotificationDelegate : NSObject <UNUserNotificationCenterDelegate>
@property(nonatomic, strong) id<UNUserNotificationCenterDelegate> previous;
@property(nonatomic) ConNotificationHandler handler;
@end

@implementation ConNotificationDelegate
- (BOOL)respondsToSelector:(SEL)selector {
    return [super respondsToSelector:selector] || [self.previous respondsToSelector:selector];
}

- (id)forwardingTargetForSelector:(SEL)selector {
    return [self.previous respondsToSelector:selector] ? self.previous : [super forwardingTargetForSelector:selector];
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
        didReceiveNotificationResponse:(UNNotificationResponse *)response
        withCompletionHandler:(void (^)(void))completionHandler {
    id value = response.notification.request.content.userInfo[ConSurfaceKey];
    if (!value && [self.previous respondsToSelector:_cmd]) {
        [self.previous userNotificationCenter:center didReceiveNotificationResponse:response
                        withCompletionHandler:completionHandler];
        return;
    }
    if ([value isKindOfClass:NSString.class] &&
        [response.actionIdentifier isEqualToString:UNNotificationDefaultActionIdentifier]) {
        NSUUID *surface = [[NSUUID alloc] initWithUUIDString:value];
        if (surface) {
            uuid_t bytes;
            [surface getUUIDBytes:bytes];
            self.handler(bytes);
        }
    }
    completionHandler();
}
@end

void con_ghostty_install_notification_handler(ConNotificationHandler handler) {
    if (!NSBundle.mainBundle.bundleIdentifier.length) return;
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    static ConNotificationDelegate *delegate; // The center keeps a weak reference.
    delegate = [ConNotificationDelegate new];
    delegate.previous = center.delegate;
    delegate.handler = handler;
    center.delegate = delegate;
}

bool con_ghostty_show_desktop_notification(const char *title, const char *body, const unsigned char *source) {
    if (title == NULL || body == NULL || !NSBundle.mainBundle.bundleIdentifier.length) {
        return false;
    }

    NSString *notificationTitle = [NSString stringWithUTF8String:title];
    NSString *notificationBody = [NSString stringWithUTF8String:body];
    if (notificationTitle == nil || notificationBody == nil) {
        return false;
    }

    NSUUID *surface = [[NSUUID alloc] initWithUUIDBytes:source];
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    UNAuthorizationOptions options = UNAuthorizationOptionAlert | UNAuthorizationOptionSound;
    [center requestAuthorizationWithOptions:options
                          completionHandler:^(BOOL granted, NSError *error) {
        if (error != nil) {
            NSLog(@"[con-notification] authorization failed: %@", error);
            return;
        }
        if (!granted) {
            return;
        }

        UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
        content.userInfo = @{ConSurfaceKey: surface.UUIDString};
        content.title = notificationTitle;
        content.body = notificationBody;
        content.sound = UNNotificationSound.defaultSound;

        UNNotificationRequest *request = [UNNotificationRequest
            requestWithIdentifier:NSUUID.UUID.UUIDString
                           content:content
                           trigger:nil];
        [center addNotificationRequest:request
                 withCompletionHandler:^(NSError *scheduleError) {
            if (scheduleError != nil) {
                NSLog(@"[con-notification] scheduling failed: %@", scheduleError);
            }
        }];
    }];

    return true;
}

// Read-only unless the user explicitly requests permission from Settings.
// The completion owns context and must consume it exactly once, on any queue.
typedef void (*ConAlertCompletion)(void *, int);
void con_read_alert_style(bool request, void *context, ConAlertCompletion finish) {
    if (!NSBundle.mainBundle.bundleIdentifier.length) {
        finish(context, 0);
        return;
    }
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    void (^readStyle)(void) = ^{
        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
            int style = 0;
            if (settings.authorizationStatus == UNAuthorizationStatusNotDetermined) style = 1;
            else if (settings.authorizationStatus == UNAuthorizationStatusDenied) style = 2;
            else if (settings.alertSetting == UNNotificationSettingDisabled ||
                     settings.alertStyle == UNAlertStyleNone) style = 3;
            else if (settings.alertStyle == UNAlertStyleBanner) style = 4;
            else if (settings.alertStyle == UNAlertStyleAlert) style = 5;
            finish(context, style);
        }];
    };
    if (!request) {
        readStyle();
        return;
    }
    [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound
                         completionHandler:^(BOOL __unused granted, NSError *error) {
        if (error) finish(context, 0);
        else readStyle();
    }];
}

// Bundle IDs differ between channels. Unbundled builds open the notification list.
bool con_notification_preferences_url(char *buffer, size_t length) {
    NSString *url = @"x-apple.systempreferences:com.apple.Notifications-Settings.extension";
    NSString *identifier = NSBundle.mainBundle.bundleIdentifier;
    if (identifier.length) url = [url stringByAppendingFormat:@"?id=%@", identifier];
    return [url getCString:buffer maxLength:length encoding:NSUTF8StringEncoding];
}
