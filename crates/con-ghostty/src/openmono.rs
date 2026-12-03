//! Unmodified OpenMono Nerd v1.001 faces from anomalyco/openmono.
pub const FAMILY: &str = "OpenMono Nerd";

pub const FACES: [&[u8]; 4] = [
    include_bytes!("../../../assets/fonts/openmono/OpenMonoNerd-Regular.ttf"),
    include_bytes!("../../../assets/fonts/openmono/OpenMonoNerd-Bold.ttf"),
    include_bytes!("../../../assets/fonts/openmono/OpenMonoNerd-Italic.ttf"),
    include_bytes!("../../../assets/fonts/openmono/OpenMonoNerd-BoldItalic.ttf"),
];

/// Ghostty discovers process fonts through CoreText, independently of GPUI.
#[cfg(target_os = "macos")]
pub fn register_with_core_text() {
    use std::ffi::c_void;
    use std::ptr;

    type Ref = *const c_void;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGDataProviderCreateWithData(
            info: *mut c_void,
            data: Ref,
            size: usize,
            release: Option<unsafe extern "C" fn(*mut c_void, Ref, usize)>,
        ) -> Ref;
        fn CGFontCreateWithDataProvider(provider: Ref) -> Ref;
    }
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerRegisterGraphicsFont(font: Ref, error: *mut Ref) -> u8;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: Ref);
    }

    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| {
        for face in FACES {
            // SAFETY: the bundled bytes outlive the process, and each
            // non-null Create result is balanced by CFRelease.
            unsafe {
                let provider = CGDataProviderCreateWithData(
                    ptr::null_mut(), face.as_ptr().cast(), face.len(), None,
                );
                if provider.is_null() {
                    log::warn!("Could not load a bundled OpenMono Nerd face");
                    continue;
                }
                let font = CGFontCreateWithDataProvider(provider);
                CFRelease(provider);
                if font.is_null() {
                    log::warn!("Could not create a bundled OpenMono Nerd face");
                    continue;
                }
                if CTFontManagerRegisterGraphicsFont(font, ptr::null_mut()) == 0 {
                    log::debug!("CoreText did not register an OpenMono Nerd face (it may already be installed)");
                }
                CFRelease(font);
            }
        }
    });
}
