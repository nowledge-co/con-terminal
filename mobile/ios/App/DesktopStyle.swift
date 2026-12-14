import SwiftUI

/// Matches the workspace palette before the desktop page loads.
struct DesktopPalette {
    let dark: Bool

    init(_ scheme: ColorScheme) { dark = scheme == .dark }

    var canvas: Color {
        dark ? Color(red: 21/255, green: 21/255, blue: 26/255)
             : Color(red: 243/255, green: 242/255, blue: 245/255)
    }

    var paper: Color { dark ? Color(red: 35/255, green: 35/255, blue: 41/255) : .white }

    var ink: Color {
        dark ? Color(red: 239/255, green: 237/255, blue: 242/255)
             : Color(red: 36/255, green: 36/255, blue: 43/255)
    }

    var accent: Color {
        dark ? Color(red: 167/255, green: 190/255, blue: 1)
             : Color(red: 49/255, green: 92/255, blue: 175/255)
    }
}

struct TerminalEmblem: View {
    private static let artwork = Bundle.main
        .url(forResource: "session-terminal", withExtension: "webp", subdirectory: "TerminalAssets")
        .flatMap { UIImage(contentsOfFile: $0.path) }

    private var image: Image {
        if let artwork = Self.artwork { return Image(uiImage: artwork) }
        return Image(systemName: "terminal")
    }

    var body: some View {
        image
            .resizable().scaledToFit()
            .accessibilityHidden(true)
    }
}

struct DesktopActionStyle: ButtonStyle {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        let palette = DesktopPalette(scheme)
        configuration.label
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(enabled ? palette.canvas : palette.ink.opacity(0.54))
            .padding(.horizontal, 16)
            .frame(minHeight: 46)
            .background(palette.ink.opacity(enabled ? 1 : 0.08), in: RoundedRectangle(cornerRadius: 13))
            .contentShape(Rectangle())
            .opacity(configuration.isPressed ? 0.8 : 1)
            .scaleEffect(configuration.isPressed && !reduceMotion ? 0.975 : 1)
            .animation(reduceMotion ? nil : .easeOut(duration: 0.14), value: configuration.isPressed)
            .animation(reduceMotion ? nil : .easeOut(duration: 0.16), value: enabled)
    }
}
