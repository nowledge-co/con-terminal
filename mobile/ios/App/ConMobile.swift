import AVFoundation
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
    @State private var confirmForget = false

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
                        Button("Forget desktop…", role: .destructive) { confirmForget = true }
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
            .confirmationDialog("Forget this desktop?", isPresented: $confirmForget, titleVisibility: .visible) {
                Button("Forget desktop", role: .destructive) {
                    notifications.forget(origin: desktop)
                    desktop = ""
                    requestedChallenge = nil
                    error = nil
                }
            } message: {
                Text("This removes the saved address and alerts from this app. You can revoke device access in con on the desktop.")
            }
            .onReceive(notifications.$destination) { target in
                guard let target else { return }
                if target.fragment.contains(where: { $0.name == "surface" }) {
                    desktop = target.origin
                }
                if target.origin == desktop { show(desktop, fragment: target.fragment) }
                notifications.destination = nil
            }
        }
        .onOpenURL(perform: requestAlerts)
        .fullScreenCover(item: $connection) { session in
            TerminalScreen(url: session.url, close: { connection = nil }, requestAlerts: requestAlerts)
                .id(session.id)
        }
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

    private func requestAlerts(_ url: URL) {
        guard url.scheme == "con-mobile", url.host == "notifications",
              let parameters = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
              parameters.first(where: { $0.name == "origin" })?.value == desktop,
              let raw = parameters.first(where: { $0.name == "challenge" })?.value,
              let challenge = UUID(uuidString: raw) else { return }
        connection = nil
        requestedChallenge = challenge
    }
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
