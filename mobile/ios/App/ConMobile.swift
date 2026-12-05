import AVFoundation
import SafariServices
import SwiftUI
import VisionKit

private struct Connection: Identifiable {
    let url: URL
    let id = UUID()
}

@main
struct ConMobile: App {
    @UIApplicationDelegateAdaptor(NotificationDelegate.self) private var notifications
    var body: some Scene { WindowGroup { DesktopView() } }
}

private struct DesktopView: View {
    @EnvironmentObject private var notifications: NotificationDelegate
    @AppStorage("desktopOrigin") private var desktop = ""
    @State private var address = ""
    @State private var error: String?
    @State private var connection: Connection?
    @State private var scanning = false
    @State private var scanned: String?
    @State private var requestedChallenge: UUID?

    private func show(_ origin: String, fragment: [URLQueryItem]) {
        guard var url = URLComponents(string: origin) else { return }
        var parameters = URLComponents()
        parameters.queryItems = fragment + [URLQueryItem(name: "ios", value: "1")]
        url.percentEncodedFragment = parameters.percentEncodedQuery
        if let target = url.url { connection = Connection(url: target) }
    }

    private func connect(_ text: String) {
        guard var parts = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              parts.scheme?.lowercased() == "https", let host = parts.host, !host.isEmpty,
              parts.user == nil, parts.password == nil, parts.query == nil,
              ["", "/"].contains(parts.path), let url = parts.url else {
            error = "Use the HTTPS address or pairing link from con on your desktop."
            return
        }
        let pairing = URLComponents(string: "?" + (url.fragment ?? ""))?.queryItems?.filter { $0.name == "pair" } ?? []
        parts.fragment = nil
        parts.host = host.lowercased()
        if parts.port == 443 { parts.port = nil }
        parts.path = ""
        desktop = parts.string ?? ""
        address = ""
        error = nil
        show(desktop, fragment: pairing)
    }

    var body: some View {
        NavigationStack {
            Form {
                if let challenge = requestedChallenge {
                    Section {
                        Button("Enable Alerts") {
                            requestedChallenge = nil
                            Task { await notifications.begin(origin: desktop, challenge: challenge) }
                        }
                        Button("Cancel", role: .cancel) { requestedChallenge = nil }
                    } header: { Text("Terminal alerts") }
                      footer: { Text("Receive activity from " + (URL(string: desktop)?.host ?? desktop) + " on this device.") }
                }
                if let saved = URL(string: desktop), let host = saved.host {
                    Section("Your desktop") {
                        Button { connect(desktop) } label: { Label(host, systemImage: "desktopcomputer") }
                    }
                }
                Section {
                    if DataScannerViewController.isSupported && DataScannerViewController.isAvailable {
                        Button {
                            Task {
                                if await AVCaptureDevice.requestAccess(for: .video) { scanning = true }
                                else { error = "Camera access is off. Paste the link or enable the camera in Settings." }
                            }
                        } label: { Label("Scan pairing code", systemImage: "qrcode.viewfinder") }
                    }
                    TextField("HTTPS address or pairing link", text: $address)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                        .keyboardType(.URL).privacySensitive().submitLabel(.go).onSubmit { connect(address) }
                    Button("Connect") { connect(address) }.disabled(address.isEmpty)
                    if let error { Text(error).foregroundStyle(.secondary) }
                    if let status = notifications.message { Text(status).foregroundStyle(.secondary) }
                } header: { Text("Connect a desktop") }
                  footer: { Text("Open the phone button in con to get a pairing link.") }
            }
            .navigationTitle("Desktops")
            .onReceive(notifications.$destination) { target in
                guard let target else { return }
                if target.fragment.contains(where: { $0.name == "surface" }) {
                    desktop = target.origin
                }
                if target.origin == desktop { show(desktop, fragment: target.fragment) }
                notifications.destination = nil
            }
        }
        .onOpenURL { url in
            guard url.scheme == "con-mobile", url.host == "notifications",
                  let parameters = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
                  parameters.first(where: { $0.name == "origin" })?.value == desktop,
                  let raw = parameters.first(where: { $0.name == "challenge" })?.value,
                  let challenge = UUID(uuidString: raw) else { return }
            connection = nil
            requestedChallenge = challenge
        }
        .fullScreenCover(item: $connection) { SafariView(url: $0.url).ignoresSafeArea() }
        .sheet(isPresented: $scanning, onDismiss: {
            if let scanned { self.scanned = nil; connect(scanned) }
        }) {
            NavigationStack {
                Scanner(found: { value in scanned = value; scanning = false },
                        unavailable: { scanning = false; error = "The camera is unavailable. Paste the desktop link to connect." })
                    .navigationTitle("Scan desktop code").navigationBarTitleDisplayMode(.inline)
                    .toolbar { Button("Cancel") { scanning = false } }
            }
        }
    }
}

private struct SafariView: UIViewControllerRepresentable {
    let url: URL
    @Environment(\.dismiss) private var dismiss
    func makeCoordinator() -> Delegate { Delegate { dismiss() } }
    func makeUIViewController(context: Context) -> SFSafariViewController {
        let controller = SFSafariViewController(url: url)
        controller.delegate = context.coordinator
        return controller
    }
    final class Delegate: NSObject, SFSafariViewControllerDelegate {
        let close: () -> Void
        init(_ close: @escaping () -> Void) { self.close = close }
        func safariViewControllerDidFinish(_ controller: SFSafariViewController) { close() }
    }
    func updateUIViewController(_ controller: SFSafariViewController, context: Context) {}
}

private struct Scanner: UIViewControllerRepresentable {
    let found: (String) -> Void
    let unavailable: () -> Void
    func makeCoordinator() -> Delegate { Delegate(found, unavailable) }
    func makeUIViewController(context: Context) -> DataScannerViewController {
        let controller = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])],
                                                   isHighlightingEnabled: true)
        controller.delegate = context.coordinator
        return controller
    }
    func updateUIViewController(_ controller: DataScannerViewController, context: Context) {
        guard !controller.isScanning else { return }
        DispatchQueue.main.async {
            do { try controller.startScanning() } catch { unavailable() }
        }
    }
    static func dismantleUIViewController(_ controller: DataScannerViewController, coordinator: Delegate) {
        controller.stopScanning()
    }
    final class Delegate: NSObject, DataScannerViewControllerDelegate {
        let found: (String) -> Void
        let unavailable: () -> Void
        init(_ found: @escaping (String) -> Void, _ unavailable: @escaping () -> Void) {
            self.found = found; self.unavailable = unavailable
        }
        func dataScanner(_ dataScanner: DataScannerViewController, becameUnavailableWithError error: DataScannerViewController.ScanningUnavailable) {
            unavailable()
        }
        func dataScanner(_ scanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for case .barcode(let code) in items {
                if let text = code.payloadStringValue, text.lowercased().hasPrefix("https://") {
                    scanner.stopScanning(); found(text); return
                }
            }
        }
    }
}
