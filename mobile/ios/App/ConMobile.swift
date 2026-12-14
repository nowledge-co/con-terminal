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
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @FocusState private var editingAddress: Bool
    private var palette: DesktopPalette { DesktopPalette(scheme) }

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
        editingAddress = false
        desktop = parts.string ?? ""
        address = ""
        error = nil
        show(desktop, fragment: pairing)
    }

    private var canScan: Bool {
        DataScannerViewController.isSupported && DataScannerViewController.isAvailable
    }

    private func scan() {
        editingAddress = false
        Task {
            if await AVCaptureDevice.requestAccess(for: .video) { scanning = true }
            else { error = "Camera access is off. Paste the link or enable the camera in Settings." }
        }
    }

    @ViewBuilder
    private func group<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        VStack(spacing: 0, content: content)
            .background(palette.paper)
            .clipShape(RoundedRectangle(cornerRadius: 20))
            .shadow(color: .black.opacity(palette.dark ? 0.18 : 0.055), radius: 2, y: 1)
    }

    private var rowDivider: some View {
        Divider().padding(.leading, 52).padding(.trailing, 12)
    }

    private func row(_ title: String, icon: String, disclosure: Bool = false) -> some View {
        HStack(spacing: 10) {
            Image(systemName: icon)
                .font(.system(size: 15, weight: .medium))
                .frame(width: 30, height: 30)
                .background(.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 8))
                .accessibilityHidden(true)
            Text(title)
                .font(.subheadline.weight(.semibold))
                .lineLimit(2)
                .truncationMode(.middle)
            Spacer(minLength: 8)
            if disclosure {
                Image(systemName: "chevron.right")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
        }
        .foregroundStyle(palette.ink)
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .frame(minHeight: 54)
        .contentShape(Rectangle())
    }

    private var muted: Color { palette.ink.opacity(0.72) }

    private var hasAddress: Bool {
        !address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private var linkForm: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text("Pairing link or desktop address")
                .font(.footnote.weight(.medium))
                .foregroundStyle(muted)
                .accessibilityHidden(true)
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { linkField.frame(minWidth: 104); connectButton }
                VStack(alignment: .trailing, spacing: 8) { linkField; connectButton }
            }
        }
        .padding(14)
    }

    private var linkField: some View {
        TextField("Pairing link or desktop address", text: $address,
                  prompt: Text("https://").foregroundStyle(muted))
            .accessibilityLabel("Pairing link or desktop address")
            .textInputAutocapitalization(.never).autocorrectionDisabled()
            .focused($editingAddress)
            .onChange(of: address) { error = nil }
            .keyboardType(.URL).privacySensitive().submitLabel(.go).onSubmit { connect(address) }
            .font(.subheadline)
            .padding(.horizontal, 10)
            .frame(minHeight: 46)
            .background(palette.ink.opacity(0.055), in: RoundedRectangle(cornerRadius: 13))
            .overlay {
                RoundedRectangle(cornerRadius: 13)
                    .strokeBorder(palette.accent.opacity(editingAddress ? 0.75 : 0), lineWidth: 1.5)
                    .allowsHitTesting(false)
            }
            .animation(reduceMotion ? nil : .easeOut(duration: 0.15), value: editingAddress)
    }

    private var connectButton: some View {
        Button("Connect") { connect(address) }
            .buttonStyle(DesktopActionStyle())
            .disabled(!hasAddress)
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if let challenge = requestedChallenge {
                        group {
                            Button {
                                requestedChallenge = nil
                                Task { await notifications.begin(origin: desktop, challenge: challenge) }
                            } label: { row("Enable terminal alerts", icon: "bell") }
                            .buttonStyle(.plain)
                            rowDivider
                            Button { requestedChallenge = nil } label: { row("Cancel", icon: "xmark") }
                                .buttonStyle(.plain)
                        }
                    }
                    if let saved = URL(string: desktop), let host = saved.host {
                        group {
                            Button { connect(desktop) } label: {
                                row(host, icon: "terminal", disclosure: true)
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Open " + host)
                            rowDivider
                            Button { confirmForget = true } label: {
                                row("Forget desktop", icon: "trash")
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    HStack(spacing: 10) {
                        TerminalEmblem().frame(width: 46, height: 46)
                        Text(desktop.isEmpty ? "Pair a desktop" : "Pair another desktop")
                            .font(.title3.weight(.semibold))
                            .accessibilityAddTraits(.isHeader)
                    }
                    .padding(.top, 8)
                    group {
                        if canScan {
                            Button(action: scan) {
                                row("Scan pairing code", icon: "qrcode.viewfinder", disclosure: true)
                            }
                            .buttonStyle(.plain)
                            rowDivider
                        }
                        linkForm
                    }
                    Text("On your desktop, open con and choose **Pair a phone**.")
                        .font(.footnote)
                        .foregroundStyle(muted)
                        .padding(.horizontal, 12)
                    if let error {
                        Text(error).font(.footnote).foregroundStyle(.red).padding(.horizontal, 12)
                    }
                    if let status = notifications.message {
                        Text(status).font(.footnote).foregroundStyle(muted).padding(.horizontal, 12)
                    }
                }
                .foregroundStyle(palette.ink)
                .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: error)
                .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: requestedChallenge)
                .frame(maxWidth: 440)
                .padding(.horizontal, 20)
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity)
            }
            .scrollDismissesKeyboard(.interactively)
            .background(palette.canvas.ignoresSafeArea())
            .navigationTitle("Desktops")
            .navigationBarTitleDisplayMode(.inline)
            .confirmationDialog("Forget this desktop?", isPresented: $confirmForget, titleVisibility: .visible) {
                Button("Forget desktop", role: .destructive) {
                    let forgotten = URL(string: desktop)
                    notifications.forget(origin: desktop)
                    desktop = ""
                    if let forgotten { Task { await PairingCredential.forget(forgotten) } }
                    address = ""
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
        .tint(palette.accent)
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
