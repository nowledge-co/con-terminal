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
    var body: some Scene { WindowGroup { DesktopView() } }
}

private struct DesktopView: View {
    @AppStorage("desktopOrigin") private var desktop = ""
    @State private var address = ""
    @State private var error: String?
    @State private var connection: Connection?
    @State private var scanning = false
    @State private var scanned: String?

    private func connect(_ text: String) {
        guard var parts = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              parts.scheme?.lowercased() == "https", let host = parts.host, !host.isEmpty,
              parts.user == nil, parts.password == nil, parts.query == nil,
              ["", "/"].contains(parts.path), let url = parts.url else {
            error = "Use the HTTPS address or pairing link from con on your desktop."
            return
        }
        parts.fragment = nil
        desktop = parts.string ?? ""
        address = ""
        error = nil
        connection = Connection(url: url)
    }

    var body: some View {
        NavigationStack {
            Form {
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
                } header: { Text("Connect a desktop") }
                  footer: { Text("Open the phone button in con to get a pairing link.") }
            }
            .navigationTitle("Desktops")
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
