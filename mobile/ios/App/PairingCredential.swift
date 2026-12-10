import Security
import WebKit

/// Keeps a paired desktop recoverable if WebKit loses its persistent cookie.
@MainActor
enum PairingCredential {
    static let name = "__Host-con-remote"

    private struct Saved: Codable {
        let value: String
        let expires: Date
    }

    private static var installation: String {
        let defaults = UserDefaults.standard
        let key = "pairingCredentialInstallation"
        if let existing = defaults.string(forKey: key) { return existing }
        let id = UUID().uuidString
        defaults.set(id, forKey: key)
        return id
    }

    private static func item(for url: URL) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "co.nowledge.terminal.mobile.pairing",
            kSecAttrAccount as String: "\(installation):\(url.host?.lowercased() ?? ""):\(url.port ?? 443)",
        ]
    }

    private static func matching(_ cookie: HTTPCookie, url: URL) -> Bool {
        cookie.name == name && cookie.domain.lowercased() == url.host?.lowercased() &&
            cookie.path == "/" && cookie.isSecure && cookie.isHTTPOnly
    }

    private static func valid(_ value: String) -> Bool {
        value.utf8.count == 43 && value.utf8.allSatisfy {
            (65...90).contains($0) || (97...122).contains($0) || (48...57).contains($0) || $0 == 45 || $0 == 95
        }
    }

    static func save(from store: WKHTTPCookieStore, for url: URL) async {
        guard let cookie = await store.allCookies().first(where: { matching($0, url: url) }),
              let expires = cookie.expiresDate, expires > Date(), valid(cookie.value),
              let data = try? JSONEncoder().encode(Saved(value: cookie.value, expires: expires)) else { return }
        let query = item(for: url)
        let values = [kSecValueData as String: data]
        if SecItemUpdate(query as CFDictionary, values as CFDictionary) == errSecItemNotFound {
            var entry = query.merging(values) { _, newValue in newValue }
            entry[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            SecItemAdd(entry as CFDictionary, nil)
        }
    }

    static func restore(into store: WKHTTPCookieStore, for url: URL) async {
        let cookies = await store.allCookies()
        guard !cookies.contains(where: { matching($0, url: url) }) else { return }
        var query = item(for: url)
        query[kSecReturnData as String] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data, let saved = try? JSONDecoder().decode(Saved.self, from: data),
              valid(saved.value), saved.expires > Date() else { return }
        let seconds = Int(saved.expires.timeIntervalSinceNow)
        guard seconds > 0 else { return }
        let header = setCookieHeader(value: saved.value, expires: saved.expires)
        if let cookie = HTTPCookie.cookies(withResponseHeaderFields: ["Set-Cookie": header], for: url).first,
           matching(cookie, url: url) {
            await store.setCookie(cookie)
        }
    }

    static func setCookieHeader(value: String, expires: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone(secondsFromGMT: 0)
        formatter.dateFormat = "EEE, dd MMM yyyy HH:mm:ss 'GMT'"
        return "\(name)=\(value); Expires=\(formatter.string(from: expires)); Secure; HttpOnly; SameSite=Strict; Path=/"
    }

    static func forget(_ url: URL) async {
        SecItemDelete(item(for: url) as CFDictionary)
        let store = WKWebsiteDataStore.default().httpCookieStore
        for cookie in await store.allCookies() where matching(cookie, url: url) {
            await store.deleteCookie(cookie)
        }
    }
}
