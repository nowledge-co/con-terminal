import SwiftUI
import WebKit

struct TerminalScreen: View {
    let url: URL
    let close: () -> Void
    let requestAlerts: (URL) -> Void
    @State private var failed = false
    @State private var attempt = 0

    var body: some View {
        Group {
            if failed {
                ContentUnavailableView {
                    Label("Desktop unavailable", systemImage: "desktopcomputer")
                } description: {
                    Text(url.host ?? "")
                } actions: {
                    Button("Try again") { attempt += 1; failed = false }
                    Button("Back to desktops", action: close)
                }
            } else {
                TerminalWebView(url: url, close: close, requestAlerts: requestAlerts,
                                failed: { failed = true }).id(attempt)
            }
        }
        .accessibilityAction(.escape, close)
    }
}

private struct TerminalWebView: UIViewRepresentable {
    let url: URL
    let close: () -> Void
    let requestAlerts: (URL) -> Void
    let failed: () -> Void

    func makeCoordinator() -> Delegate { Delegate(self) }

    func makeUIView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        configuration.applicationNameForUserAgent = "conMobileEmbedded/1 conLocalAssets/1"
        TerminalAssets.install(in: configuration)
        let view = WKWebView(frame: .zero, configuration: configuration)
        view.navigationDelegate = context.coordinator
        let back = UIScreenEdgePanGestureRecognizer(target: context.coordinator,
                                                     action: #selector(Delegate.swiped(_:)))
        back.edges = .left
        view.addGestureRecognizer(back)
        view.load(URLRequest(url: url))
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {}

    final class Delegate: NSObject, WKNavigationDelegate {
        let screen: TerminalWebView
        init(_ screen: TerminalWebView) { self.screen = screen }

        @objc func swiped(_ gesture: UIScreenEdgePanGestureRecognizer) {
            if gesture.state == .ended, gesture.translation(in: gesture.view).x > 70 { screen.close() }
        }

        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            guard let target = action.request.url else { decisionHandler(.cancel); return }
            if target.scheme == "con-mobile" {
                decisionHandler(.cancel)
                let source = action.sourceFrame.securityOrigin
                guard action.sourceFrame.isMainFrame, source.protocol == "https",
                      source.host.lowercased() == screen.url.host?.lowercased(),
                      (source.port == 0 ? 443 : source.port) == (screen.url.port ?? 443) else { return }
                if target.host == "notifications" { screen.requestAlerts(target) }
                if target.host == "desktops" { screen.close() }
                return
            }
            // Allow HTTPS redirects for Cloudflare Access and the user's identity provider.
            if action.targetFrame?.isMainFrame == true && target.scheme != "https" {
                decisionHandler(.cancel)
            } else {
                decisionHandler(.allow)
            }
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                     withError error: Error) {
            if (error as NSError).code != NSURLErrorCancelled { screen.failed() }
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            if (error as NSError).code != NSURLErrorCancelled { screen.failed() }
        }

        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { screen.failed() }
    }
}
