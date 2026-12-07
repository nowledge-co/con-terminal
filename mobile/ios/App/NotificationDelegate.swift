import UIKit
import UserNotifications

/// APNs carries a random route identifier. Only a locally remembered desktop can be opened.
final class NotificationDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate, ObservableObject {
    struct Destination {
        let origin: String
        let fragment: [URLQueryItem]
    }
    struct Enrollment: Codable {
        let origin: String
        let route: UUID
        let challenge: UUID
        let created: Date
    }

    @Published var destination: Destination?
    @Published var message: String?
    private var sending: UUID?
    private let store = UserDefaults.standard
    private let pendingKey = "nativePush.pending"
    private let activeKey = "nativePush.active"
    private let relay = URL(string: "https://con-push.nowledge.co/v1/enroll")!

    private func read(_ key: String) -> Enrollment? {
        guard let encoded = store.data(forKey: key) else { return nil }
        return try? JSONDecoder().decode(Enrollment.self, from: encoded)
    }

    @MainActor
    func forget(origin: String) {
        for key in [pendingKey, activeKey] where read(key)?.origin == origin {
            store.removeObject(forKey: key)
        }
        if destination?.origin == origin { destination = nil }
        message = nil
    }

    @MainActor
    func begin(origin: String, challenge: UUID) async {
        do {
            guard try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) else {
                message = "Allow notifications for con in Settings, then try again."
                return
            }
            let enrollment = Enrollment(origin: origin, route: UUID(), challenge: challenge, created: Date())
            store.set(try JSONEncoder().encode(enrollment), forKey: pendingKey)
            message = "Connecting notifications to this desktop…"
            UIApplication.shared.registerForRemoteNotifications()
        } catch {
            message = "Could not enable notifications. Try again."
        }
    }

    @MainActor
    private func sendEnrollment(token: Data, enrollment: Enrollment) {
        guard sending != enrollment.route, Date().timeIntervalSince(enrollment.created) < 600 else { return }
        sending = enrollment.route
        Task {
            do {
                var request = URLRequest(url: relay, timeoutInterval: 15)
                request.httpMethod = "POST"
                request.setValue("application/json", forHTTPHeaderField: "Content-Type")
                request.httpBody = try JSONSerialization.data(withJSONObject: [
                    "token": token.map { String(format: "%02x", $0) }.joined(),
                    "route": enrollment.route.uuidString.lowercased()
                ])
                let (_, response) = try await URLSession.shared.data(for: request)
                guard (response as? HTTPURLResponse)?.statusCode == 204 else { throw URLError(.badServerResponse) }
                if read(pendingKey)?.route == enrollment.route {
                    message = "Waiting for Apple to verify this device. If an alert appears, tap it to finish."
                }
            } catch {
                if read(pendingKey)?.route == enrollment.route { message = "Could not reach the notification service. Try again in desktop settings." }
            }
        }
    }

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data) {
        if let pending = read(pendingKey) {
            Task { @MainActor in sendEnrollment(token: token, enrollment: pending) }
        }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        message = "Apple could not register this device for notifications. Try again."
    }

    @MainActor
    func receive(_ payload: [AnyHashable: Any], tapped: Bool) -> Bool {
        guard let route = (payload["route"] as? String).flatMap(UUID.init(uuidString:)) else { return false }
        if let ticket = payload["ticket"] as? String {
            guard let pending = read(pendingKey), pending.route == route,
                  Date().timeIntervalSince(pending.created) < 600,
                  (120...750).contains(ticket.count), ticket.utf8.allSatisfy({
                      (65...90).contains($0) || (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95
                  }) else { return false }
            store.set(store.data(forKey: pendingKey), forKey: activeKey)
            store.removeObject(forKey: pendingKey)
            message = nil
            destination = Destination(origin: pending.origin, fragment: [
                URLQueryItem(name: "ticket", value: ticket),
                URLQueryItem(name: "challenge", value: pending.challenge.uuidString.lowercased())
            ])
            return true
        }
        guard let active = read(activeKey), active.route == route,
              let surface = (payload["surface"] as? String).flatMap(UUID.init(uuidString:)) else { return false }
        if tapped {
            destination = Destination(origin: active.origin, fragment: [
                URLQueryItem(name: "surface", value: surface.uuidString.lowercased())
            ])
        }
        return true
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                withCompletionHandler completion: @escaping (UNNotificationPresentationOptions) -> Void) {
        DispatchQueue.main.async {
            let payload = notification.request.content.userInfo
            let known = self.receive(payload, tapped: false)
            completion(known && payload["ticket"] == nil ? [.banner, .sound] : [])
        }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                withCompletionHandler completion: @escaping () -> Void) {
        DispatchQueue.main.async {
            _ = self.receive(response.notification.request.content.userInfo, tapped: true)
            completion()
        }
    }
}
