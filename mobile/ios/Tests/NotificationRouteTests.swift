import XCTest
@testable import ConMobile

@MainActor
final class NotificationRouteTests: XCTestCase {
    func testOnlyThePendingPhoneAndItsPairedOriginCanCompleteEnrollmentAndRouteATap() throws {
        let delegate = NotificationDelegate()
        let route = UUID(), nonce = UUID(), surface = UUID()
        let defaults = UserDefaults.standard
        let keys = ["nativePush.pending", "nativePush.active"]
        let previous = keys.map { defaults.object(forKey: $0) }
        defer {
            for (key, value) in zip(keys, previous) { defaults.set(value, forKey: key) }
        }
        let enrollment = NotificationDelegate.Enrollment(origin: "https://desktop.example", route: route,
                                                          challenge: nonce, created: Date())
        defaults.set(try JSONEncoder().encode(enrollment), forKey: keys[0])
        defaults.removeObject(forKey: keys[1])
        let ticket = String(repeating: "A", count: 200)
        XCTAssertFalse(delegate.receive(["route": UUID().uuidString, "ticket": ticket], tapped: true))
        XCTAssertTrue(delegate.receive(["route": route.uuidString, "ticket": ticket], tapped: false))
        XCTAssertNil(defaults.object(forKey: keys[0]))
        XCTAssertEqual(delegate.destination?.fragment.first { $0.name == "challenge" }?.value, nonce.uuidString.lowercased())
        XCTAssertFalse(delegate.receive(["route": route.uuidString, "ticket": ticket], tapped: true))
        delegate.destination = nil
        let notice = ["route": route.uuidString, "surface": surface.uuidString, "origin": "https://untrusted.example"]
        XCTAssertTrue(delegate.receive(notice, tapped: false))
        XCTAssertNil(delegate.destination)
        XCTAssertTrue(delegate.receive(notice, tapped: true))
        XCTAssertEqual(delegate.destination?.origin, enrollment.origin)
        XCTAssertEqual(delegate.destination?.fragment, [URLQueryItem(name: "surface", value: surface.uuidString.lowercased())])
        delegate.forget(origin: enrollment.origin)
        XCTAssertNil(delegate.destination)
        XCTAssertFalse(delegate.receive(notice, tapped: true))
    }
}
