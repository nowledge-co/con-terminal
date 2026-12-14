import SwiftUI
import WebKit

struct TerminalScreen: View {
    let url: URL
    let close: () -> Void
    let requestAlerts: (URL) -> Void
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var loading = true
    @State private var failed = false
    @State private var attempt = 0
    @State private var retryFailures = 0
    @State private var automaticRetry = false

    private var retryAttempt: Int? {
        scenePhase == .active && failed && automaticRetry ? attempt : nil
    }

    private func reconnect() {
        attempt += 1
        loading = true
        failed = false
    }

    private var palette: DesktopPalette { DesktopPalette(colorScheme) }

    private var connectionCover: some View {
        ScrollView {
            VStack(spacing: 16) {
                TerminalEmblem().frame(width: 60, height: 60)
                VStack(spacing: 6) {
                    HStack(spacing: 8) {
                        if !failed && !reduceMotion {
                            ProgressView().controlSize(.small).accessibilityHidden(true)
                        }
                        Text(failed ? "Desktop unavailable" : "Connecting to desktop")
                            .font(.headline)
                    }
                    if let host = url.host {
                        Text(host)
                            .font(.subheadline)
                            .foregroundStyle(palette.ink.opacity(0.72))
                            .lineLimit(2)
                            .truncationMode(.middle)
                    }
                }
                .accessibilityElement(children: .combine)
                if failed {
                    Text(automaticRetry
                         ? "con will reconnect when the desktop is reachable."
                         : "Check that con is running on your desktop, then try again.")
                        .font(.callout)
                        .foregroundStyle(palette.ink.opacity(0.72))
                    Button("Try again", action: reconnect)
                        .buttonStyle(DesktopActionStyle())
                }
                Button(action: close) {
                    Text("Back to desktops")
                        .font(.subheadline.weight(.medium))
                        .padding(.horizontal, 12)
                        .frame(minHeight: 46)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
            .multilineTextAlignment(.center)
            .foregroundStyle(palette.ink)
            .frame(maxWidth: 320)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center)
        .scrollBounceBehavior(.basedOnSize)
        .background { palette.canvas.ignoresSafeArea() }
    }

    var body: some View {
        ZStack {
            if !failed {
                TerminalWebView(url: url, isActive: scenePhase == .active, close: close, requestAlerts: requestAlerts,
                                restoring: { loading = true },
                                committed: {
                                    loading = false
                                    retryFailures = 0
                                },
                                failed: { retryable in
                                    automaticRetry = retryable
                                    retryFailures = min(retryFailures + 1, 5)
                                    failed = true
                                }).id(attempt)
                    .ignoresSafeArea(.container)
                    .accessibilityHidden(loading)
            }
            if loading || failed {
                connectionCover.transition(.opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.18), value: loading || failed)
        .background { palette.canvas.ignoresSafeArea() }
        .task(id: retryAttempt) {
            guard retryAttempt != nil else { return }
            let delay = min(30, 1 << retryFailures)
            do {
                try await Task.sleep(for: .seconds(delay))
                try Task.checkCancellation()
                if retryAttempt != nil { reconnect() }
            } catch is CancellationError {
                // Leaving the screen or backgrounding the app cancels the timer.
            } catch {}
        }
        .accessibilityAction(.escape, close)
    }
}

private struct TerminalWebView: UIViewRepresentable {
    let url: URL
    let isActive: Bool
    let close: () -> Void
    let requestAlerts: (URL) -> Void
    let restoring: () -> Void
    let committed: () -> Void
    let failed: (Bool) -> Void

    func makeCoordinator() -> Delegate { Delegate(self) }

    func makeUIView(context: Context) -> WKWebView {
        let configuration = WKWebViewConfiguration()
        configuration.applicationNameForUserAgent = "conMobileEmbedded/1 conLocalAssets/1"
        TerminalAssets.install(in: configuration)
        let view = WKWebView(frame: .zero, configuration: configuration)
        view.isOpaque = false
        view.backgroundColor = .clear
        view.scrollView.backgroundColor = .clear
        view.scrollView.contentInsetAdjustmentBehavior = .never
        view.scrollView.bounces = false
        view.navigationDelegate = context.coordinator
        let back = UIScreenEdgePanGestureRecognizer(target: context.coordinator,
                                                     action: #selector(Delegate.swiped(_:)))
        back.edges = .left
        view.addGestureRecognizer(back)
        let store = configuration.websiteDataStore.httpCookieStore
        let delegate = context.coordinator
        Task { @MainActor [weak view] in
            await PairingCredential.restore(into: store, for: url)
            guard let view else { return }
            store.add(delegate)
            view.load(URLRequest(url: url))
        }
        return view
    }

    func updateUIView(_ view: WKWebView, context: Context) {
        let wasActive = context.coordinator.isActive
        context.coordinator.isActive = isActive
        guard isActive, !wasActive, let current = view.url,
              current.scheme == url.scheme, current.host == url.host,
              (current.port ?? 443) == (url.port ?? 443) else { return }
        view.evaluateJavaScript("window.dispatchEvent(new Event('con-terminal-resume'))", completionHandler: nil)
    }

    static func dismantleUIView(_ view: WKWebView, coordinator: Delegate) {
        view.configuration.websiteDataStore.httpCookieStore.remove(coordinator)
        view.stopLoading()
    }

    final class Delegate: NSObject, WKNavigationDelegate, WKHTTPCookieStoreObserver {
        let screen: TerminalWebView
        private var attemptedProcessRecovery = false
        var isActive: Bool

        init(_ screen: TerminalWebView) {
            self.screen = screen
            self.isActive = screen.isActive
        }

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

        func webView(_ webView: WKWebView, decidePolicyFor navigationResponse: WKNavigationResponse,
                     decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
            // A tunnel gateway can return a valid HTML document with a
            // server-error status. Cancel before WebKit presents that document.
            if navigationResponse.isForMainFrame,
               let response = navigationResponse.response as? HTTPURLResponse,
               (500...599).contains(response.statusCode) {
                decisionHandler(.cancel)
                screen.failed(true)
            } else {
                decisionHandler(.allow)
            }
        }

        func cookiesDidChange(in cookieStore: WKHTTPCookieStore) {
            let url = screen.url
            Task { await PairingCredential.save(from: cookieStore, for: url) }
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            attemptedProcessRecovery = false
            screen.committed()
            cookiesDidChange(in: webView.configuration.websiteDataStore.httpCookieStore)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                     withError error: Error) {
            reportNavigationFailure(error)
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            reportNavigationFailure(error)
        }

        private func reportNavigationFailure(_ error: Error) {
            let failure = error as NSError
            guard failure.code != NSURLErrorCancelled else { return }
            let transient = failure.domain == NSURLErrorDomain && [
                NSURLErrorTimedOut, NSURLErrorCannotFindHost, NSURLErrorCannotConnectToHost,
                NSURLErrorNetworkConnectionLost, NSURLErrorDNSLookupFailed, NSURLErrorNotConnectedToInternet,
            ].contains(failure.code)
            screen.failed(transient)
        }

        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
            // A surviving WebView resumes through the page lifecycle. Reload
            // once only when the system has actually reclaimed its renderer.
            guard !attemptedProcessRecovery, webView.reload() != nil else {
                screen.failed(false)
                return
            }
            attemptedProcessRecovery = true
            screen.restoring()
        }
    }
}
