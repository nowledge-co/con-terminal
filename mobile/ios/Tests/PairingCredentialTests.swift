import WebKit
import XCTest
@testable import ConMobile

@MainActor
final class PairingCredentialTests: XCTestCase {
    func testLocalCredentialRestoresOnlyForItsDesktopAndCanBeForgotten() async throws {
        let url = try XCTUnwrap(URL(string: "https://\(UUID().uuidString.lowercased()).example.test"))
        let other = try XCTUnwrap(URL(string: "https://other.example.test"))
        let key = String(repeating: "A", count: 43)
        let cookie = try XCTUnwrap(HTTPCookie.cookies(
            withResponseHeaderFields: ["Set-Cookie": PairingCredential.setCookieHeader(value: key, expires: Date().addingTimeInterval(3600))],
            for: url
        ).first)
        let initial = WKWebsiteDataStore.nonPersistent()
        await initial.httpCookieStore.setCookie(cookie)
        let initialCookies = await initial.httpCookieStore.allCookies()
        XCTAssertEqual(initialCookies.first?.domain, url.host)
        XCTAssertTrue(initialCookies.first?.isHTTPOnly == true)
        XCTAssertNotNil(initialCookies.first?.expiresDate)
        await PairingCredential.save(from: initial.httpCookieStore, for: url)

        let fresh = WKWebsiteDataStore.nonPersistent()
        await PairingCredential.restore(into: fresh.httpCookieStore, for: other)
        let unrelated = await fresh.httpCookieStore.allCookies()
        XCTAssertTrue(unrelated.isEmpty)
        await PairingCredential.restore(into: fresh.httpCookieStore, for: url)
        let recovered = await fresh.httpCookieStore.allCookies()
        XCTAssertEqual(recovered.first?.value, key)
        XCTAssertTrue(recovered.first?.isHTTPOnly == true)
        await PairingCredential.forget(url)
        await PairingCredential.forget(other)

        let afterForget = WKWebsiteDataStore.nonPersistent()
        await PairingCredential.restore(into: afterForget.httpCookieStore, for: url)
        let forgotten = await afterForget.httpCookieStore.allCookies()
        XCTAssertTrue(forgotten.isEmpty)
    }
}
