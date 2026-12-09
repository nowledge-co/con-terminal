import Foundation
import WebKit

/// Serves only packaged terminal resources. The desktop remains the origin of
/// pairing, terminal data and the version-matched Ghostty engine.
final class TerminalAssets: NSObject, WKURLSchemeHandler {
    static let scheme = "con-assets"

    private static let contentTypes = [
        "png": "image/png", "webp": "image/webp",
    ]

    // WebKit permits images from a custom scheme but applies CORS to web
    // fonts and CSS masks. Supply those bytes directly at document start.
    static func install(in configuration: WKWebViewConfiguration) {
        configuration.setURLSchemeHandler(TerminalAssets(), forURLScheme: scheme)
        configuration.userContentController.addUserScript(
            WKUserScript(source: documentStart, injectionTime: .atDocumentStart,
                         forMainFrameOnly: true)
        )
    }

    private static let documentStart: String = {
        let icons = Bundle.main.urls(forResourcesWithExtension: "svg", subdirectory: "TerminalAssets") ?? []
        var artwork: [String: String] = [:]
        for url in icons {
            if let data = try? Data(contentsOf: url) {
                artwork[url.deletingPathExtension().lastPathComponent] = data.base64EncodedString()
            }
        }
        let font = Bundle.main.url(forResource: "openmono-nerd", withExtension: "woff2",
                                   subdirectory: "TerminalAssets")
            .flatMap { try? Data(contentsOf: $0) }?.base64EncodedString() ?? ""
        guard let json = try? JSONEncoder().encode(artwork) else { return "" }
        return """
        (() => {
          let finish;
          globalThis.conLocalTerminalFont = new Promise(resolve => { finish = resolve; });
          const install = () => {
            const root = document.documentElement;
            if (!root.hasAttribute("data-local-assets")) { finish(false); return; }
            for (const [icon, data] of Object.entries(\(String(decoding: json, as: UTF8.self)))) {
              root.style.setProperty("--con-asset-" + icon, 'url("data:image/svg+xml;base64,' + data + '")');
            }
            try {
              const binary = atob("\(font)");
              if (!binary.length) { finish(false); return; }
              const bytes = new Uint8Array(binary.length);
              for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
              const face = new FontFace("OpenMono Nerd", bytes.buffer);
              document.fonts.add(face);
              face.load().then(() => finish(true), () => finish(false));
            } catch {
              finish(false);
            }
          };
          if (document.documentElement?.hasAttribute("data-local-assets")) install();
          else {
            const ready = () => {
              head.disconnect();
              document.removeEventListener("DOMContentLoaded", ready);
              install();
            };
            const head = new MutationObserver(() => {
              if (document.documentElement?.hasAttribute("data-local-assets")) ready();
            });
            head.observe(document, { childList: true });
            document.addEventListener("DOMContentLoaded", ready, { once: true });
          }
        })();
        """
    }()

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        guard task.request.httpMethod == "GET",
              let url = task.request.url, url.host == "bundle",
              url.pathComponents.count == 3, url.pathComponents[1] == "assets",
              let mime = Self.contentTypes[url.pathExtension],
              let resource = Bundle.main.url(forResource: url.lastPathComponent,
                                              withExtension: nil, subdirectory: "TerminalAssets"),
              let data = try? Data(contentsOf: resource),
              let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                                             headerFields: ["Content-Type": mime, "Access-Control-Allow-Origin": "*"])
        else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {}
}
