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
