//! Experimental cross-device handoff. No COM objects cross bindings.
use gpu_windows::{
    Win32::{
        Foundation::HANDLE,
        Graphics::{
            Direct3D11::{ID3D11Device, ID3D11Texture2D},
            Dxgi::IDXGIKeyedMutex,
        },
    },
    core::Interface,
};

// A rejected paint must be followed by a complete strip baseline, even
// if no new PTY bytes arrive. Retry on demand only, never spin on a bad
// adapter or schedule a timer for an idle terminal.
#[derive(Default)]
pub(super) struct Retry {
    needs_baseline: bool,
    after: Option<std::time::Instant>,
}

impl Retry {
    pub(super) fn require_baseline(&mut self) {
        self.needs_baseline = true;
    }
    pub(super) fn reject(&mut self, now: std::time::Instant) {
        self.require_baseline();
        self.after = Some(now + std::time::Duration::from_secs(1));
    }
    pub(super) fn baseline_ready(&mut self) {
        self.needs_baseline = false;
    }
    pub(super) fn can_import(&self, now: std::time::Instant) -> bool {
        !self.needs_baseline && self.after.is_none_or(|after| now >= after)
    }
}

// Retain the opened resource, never the keyed lease. Keeping a strong
// reference also keeps its non-NT shared handle alive until replacement.
#[derive(Default)]
pub(super) struct Bridge(Option<Opened>);

struct Opened {
    handle: usize,
    device: ID3D11Device,
    texture: ID3D11Texture2D,
    mutex: IDXGIKeyedMutex,
}

impl Bridge {
    pub(super) fn import(
        &mut self,
        device: &ID3D11Device,
        borrowed: Option<usize>,
    ) -> Option<gpui::D3d11Surface> {
        let Some(borrowed) = borrowed else {
            self.0 = None;
            return None;
        };
        let reusable = self
            .0
            .as_ref()
            .is_some_and(|entry| entry.handle == borrowed && entry.device == *device);
        if !reusable {
            self.0 = None;
            let mut opened: Option<ID3D11Texture2D> = None;
            // SAFETY: the exporting renderer owns the handle during this call.
            unsafe { device.OpenSharedResource(HANDLE(borrowed as *mut _), &mut opened) }.ok()?;
            let texture = opened?;
            let mutex = texture.cast::<IDXGIKeyedMutex>().ok()?;
            self.0 = Some(Opened {
                handle: borrowed,
                device: device.clone(),
                texture,
                mutex,
            });
        }
        let frame = self.0.as_ref()?.snapshot();
        if frame.is_none() {
            self.0 = None;
        }
        frame
    }
}

impl Opened {
    fn snapshot(&self) -> Option<gpui::D3d11Surface> {
        let mutex = &self.mutex;
        // A timeout is a positive status, but grants no ownership.
        if unsafe { (mutex.vtable().AcquireSync)(mutex.as_raw(), 1, 0) }.0 != 0 {
            return None;
        }
        let frame = gpui::D3d11Surface::snapshot(&self.device, &self.texture);
        unsafe { mutex.ReleaseSync(0) }.ok()?;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use con_ghostty::{
        vt::VtScreen,
        windows::render::{RenderOutcome, Renderer, RendererConfig},
    };
    use gpu_windows::Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::*,
        },
    };

    fn pixels(device: &ID3D11Device, frame: &gpui::D3d11Surface) -> anyhow::Result<Vec<u8>> {
        let source: ID3D11Texture2D =
            unsafe { frame.view_on(device).unwrap().GetResource()? }.cast()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        let mut staging = None;
        unsafe {
            source.GetDesc(&mut desc);
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let dst = staging.unwrap();
            let ctx = device.GetImmediateContext()?;
            ctx.CopyResource(&dst, &source);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&dst, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let mut out = Vec::new();
            for row in 0..desc.Height as usize {
                out.extend_from_slice(std::slice::from_raw_parts(
                    mapped
                        .pData
                        .cast::<u8>()
                        .add(row * mapped.RowPitch as usize),
                    desc.Width as usize * 4,
                ));
            }
            ctx.Unmap(&dst, 0);
            Ok(out)
        }
    }

    #[test]
    fn rejected_surface_needs_both_repaint_and_cooldown() {
        let mut retry = Retry::default();
        let now = std::time::Instant::now();
        let later = now + std::time::Duration::from_secs(2);
        retry.reject(now);
        assert!(!retry.can_import(later));
        retry.baseline_ready();
        assert!(!retry.can_import(now));
        assert!(retry.can_import(later));
        retry.require_baseline();
        assert!(!retry.can_import(later));
        retry.baseline_ready();
        assert!(retry.can_import(later));
    }

    fn hardware_device() -> anyhow::Result<ID3D11Device> {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        Ok(device.unwrap())
    }

    #[test]
    #[ignore = "requires two D3D11 devices on one hardware adapter"]
    fn gpu_probe() -> anyhow::Result<()> {
        let device = hardware_device()?;

        let config = RendererConfig {
            initial_width: 639,
            initial_height: 321,
            ..Default::default()
        };
        let mut renderer = Renderer::new(&config)?;
        let (cols, rows) = renderer.grid_for_dimensions(&config);
        let screen = VtScreen::new(cols, rows, None)?;
        let mut retained = Vec::new();
        let mut bridge = Bridge::default();
        for (i, text) in ["中文 e\u{301} 👩‍💻", "\r\n\x1b[31mRed", "\r\nDone"]
            .iter()
            .enumerate()
        {
            if i == 2 {
                renderer.resize(777, 399)?;
            }
            screen.feed(text.as_bytes());
            let snapshot = screen.snapshot();
            let mut frame = None;
            assert!(matches!(
                renderer.render_with_surface(
                    &snapshot,
                    &config,
                    true,
                    Some(&mut |handle| {
                        frame = bridge.import(&device, handle);
                        frame.is_some()
                    })
                )?,
                RenderOutcome::Surface
            ));
            let frame = frame.unwrap();
            assert!(matches!(
                renderer.render_with_surface(
                    &snapshot,
                    &config,
                    true,
                    Some(&mut |_| panic!("duplicate frame"))
                )?,
                RenderOutcome::Unchanged
            ));
            let RenderOutcome::Rendered { frame: cpu, .. } =
                renderer.render(&snapshot, &config, true)?
            else {
                anyhow::bail!("missing CPU baseline")
            };
            let expected = cpu.into_pixels(None).unwrap();
            assert!(pixels(&device, &frame)? == expected);
            retained.push((frame, expected));
        }
        for (frame, expected) in retained {
            assert!(pixels(&device, &frame)? == expected);
        }
        // Replace the GPUI device without touching the PTY or changing
        // the VT generation. Replay must never use the previous view.
        let next = hardware_device()?;
        let snapshot = screen.snapshot();
        let mut old = None;
        let mut new = None;
        for (target, slot) in [(&device, &mut old), (&next, &mut new)] {
            assert!(matches!(
                renderer.render_with_surface(
                    &snapshot,
                    &config,
                    true,
                    Some(&mut |handle| {
                        *slot = bridge.import(target, handle);
                        slot.is_some()
                    })
                )?,
                RenderOutcome::Surface
            ));
            let RenderOutcome::Rendered { frame, .. } =
                renderer.render(&snapshot, &config, true)?
            else {
                panic!("missing fallback after device transition");
            };
            assert!(pixels(target, slot.as_ref().unwrap())? == frame.into_pixels(None).unwrap());
        }
        assert!(old.as_ref().unwrap().view_on(&next).is_none());
        assert!(new.as_ref().unwrap().view_on(&device).is_none());
        assert!(pixels(&device, old.as_ref().unwrap())? == pixels(&next, new.as_ref().unwrap())?);

        screen.feed(b"\r\nReject");
        let mut called = false;
        let result = renderer.render_with_surface(
            &screen.snapshot(),
            &config,
            false,
            Some(&mut |_| {
                called = true;
                false
            }),
        )?;
        assert!(called && matches!(result, RenderOutcome::Rendered { .. }));
        // Simulate a vanished receiver. It accepted the handle but never
        // returned key 0. The next write must immediately recover on CPU.
        screen.feed(b"abandoned");
        assert!(matches!(
            renderer.render_with_surface(
                &screen.snapshot(),
                &config,
                false,
                Some(&mut |handle| handle.is_some())
            )?,
            RenderOutcome::Surface
        ));
        screen.feed(b"recover");
        let mut failed = false;
        let recovered = renderer.render_with_surface(
            &screen.snapshot(),
            &config,
            false,
            Some(&mut |handle| {
                failed = handle.is_none();
                false
            }),
        )?;
        assert!(failed);
        let RenderOutcome::Rendered { frame, .. } = recovered else {
            anyhow::bail!("abandoned lease did not restore a CPU frame");
        };
        let fallback = frame.into_pixels(None).unwrap();
        let mut restored = None;
        assert!(matches!(
            renderer.render_with_surface(
                &screen.snapshot(),
                &config,
                false,
                Some(&mut |handle| {
                    restored = bridge.import(&device, handle);
                    restored.is_some()
                })
            )?,
            RenderOutcome::Surface
        ));
        assert!(pixels(&device, &restored.unwrap())? == fallback);
        // Exercise a sustained lease cycle without forcing per-frame CPU
        // readback. Fence the final copy by reading the last snapshot.
        let mut last = None;
        renderer.resize(1280, 720)?;
        let mut samples = Vec::new();
        for n in 0..100 {
            let started = std::time::Instant::now();
            screen.feed(if n % 2 == 0 { b"\rA" } else { b"\rB" });
            let result = renderer.render_with_surface(
                &screen.snapshot(),
                &config,
                false,
                Some(&mut |handle| {
                    last = bridge.import(&device, handle);
                    last.is_some()
                }),
            )?;
            if n >= 10 {
                samples.push(started.elapsed().as_micros());
            }
            anyhow::ensure!(
                matches!(result, RenderOutcome::Surface),
                "lease failed at frame {n}"
            );
        }
        let RenderOutcome::Rendered { frame: cpu, .. } =
            renderer.render(&screen.snapshot(), &config, true)?
        else {
            anyhow::bail!("missing final frame")
        };
        assert!(pixels(&device, &last.unwrap())? == cpu.into_pixels(None).unwrap());
        samples.sort_unstable();
        eprintln!(
            "1280x720 VT to GPU submission (us) median={} p95={}",
            samples[45], samples[85]
        );
        screen.feed(b"\r\nTransparent");
        let translucent = RendererConfig {
            background_opacity: 0.8,
            ..config
        };
        assert!(matches!(
            renderer.render_with_surface(
                &screen.snapshot(),
                &translucent,
                true,
                Some(&mut |_| panic!("premultiplied texture must stay on image path"))
            )?,
            RenderOutcome::Rendered { .. }
        ));
        // Typical Windows startup: translucent shell, opaque full-screen
        // application, then shell again. No config or device reset.
        screen.feed(b"\x1b[?1049hTUI");
        let mut resumed = None;
        assert!(matches!(
            renderer.render_with_surface(
                &screen.snapshot(),
                &translucent,
                false,
                Some(&mut |handle| {
                    resumed = bridge.import(&device, handle);
                    resumed.is_some()
                })
            )?,
            RenderOutcome::Surface
        ));
        screen.feed(b"\x1b[?1049l");
        let RenderOutcome::Rendered { frame, .. } = renderer.render_with_surface(
            &screen.snapshot(),
            &translucent,
            true,
            Some(&mut |_| panic!("translucent shell cannot use the direct path")),
        )?
        else {
            anyhow::bail!("no shell frame after TUI")
        };
        assert!(frame.into_pixels(None).is_some());
        Ok(())
    }
}

#[cfg(test)]
#[::core::prelude::v1::test]
#[ignore = "requires an interactive Windows desktop with D3D11"]
fn gpu_window_probe() {
    use con_ghostty::{
        vt::VtScreen,
        windows::render::{RenderOutcome, Renderer, RendererConfig},
    };
    use gpui::{
        AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
        WindowBounds, WindowOptions, canvas, div, point, px, size,
    };
    struct Pair {
        second: Option<gpui::D3d11Surface>,
        frame: Option<gpui::D3d11Surface>,
    }
    impl Render for Pair {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let scale = window.scale_factor();
            let tile = |frame: Option<gpui::D3d11Surface>| {
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let Some(frame) = frame.as_ref() else { return };
                        assert!(window.paint_d3d11_surface(
                            bounds,
                            gpui::Corners::all(px(8.)),
                            frame
                        ));
                    },
                )
                .w(px(320. / scale))
                .h(px(180. / scale))
            };
            div()
                .size_full()
                .flex()
                .bg(gpui::rgb(0x202020))
                .child(tile(self.frame.clone()))
                .child(tile(self.second.clone()))
                .child(
                    div()
                        .absolute()
                        .left(px(100. / scale))
                        .top(px(50. / scale))
                        .w(px(60. / scale))
                        .h(px(60. / scale))
                        .bg(gpui::rgb(0xff0000)),
                )
        }
    }
    gpui_platform::application().run(|cx| {
        let options = WindowOptions {
            show: false,
            focus: false,
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(40.), px(40.)),
                size(px(800.), px(400.)),
            ))),
            ..Default::default()
        };
        let handle = cx
            .open_window(options, |_, cx| {
                cx.new(|_| Pair {
                    frame: None,
                    second: None,
                })
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, _| {
            window.resize(size(px(780.), px(320.)))
        })
        .unwrap();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            let cfg = RendererConfig {
                initial_width: 320,
                initial_height: 180,
                clear_color: [0., 0., 1., 1.],
                ..Default::default()
            };
            let renderer = Renderer::new(&cfg).unwrap();
            let (cols, rows) = renderer.grid_for_dimensions(&cfg);
            let vt = VtScreen::new(cols, rows, None).unwrap();
            vt.feed(b"\x1b[48;2;0;0;255m\x1b[2J");
            let other_cfg = RendererConfig {
                initial_width: 320,
                initial_height: 180,
                clear_color: [0., 1., 0., 1.],
                ..Default::default()
            };
            let mut other = Renderer::new(&other_cfg).unwrap();
            let right = VtScreen::new(cols, rows, None).unwrap();
            right.feed(b"\x1b[48;2;0;255;0m\x1b[2J");
            let mut initial_size = None;
            let mut left_bridge = Bridge::default();
            let mut right_bridge = Bridge::default();
            for n in 0..240 {
                if n == 80 || n == 160 {
                    other = Renderer::new(&other_cfg).unwrap();
                }
                if n == 120 {
                    cx.update_window(handle.into(), |_, window, _| {
                        window.resize(size(px(760.), px(360.)))
                    })
                    .unwrap();
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(250))
                        .await;
                }
                vt.feed(if n % 2 == 0 { b"\rA" } else { b"\rB" });
                handle
                    .update(cx, |view, window, cx| {
                        let device = window.d3d11_device().unwrap();
                        assert!(matches!(
                            renderer
                                .render_with_surface(
                                    &vt.snapshot(),
                                    &cfg,
                                    false,
                                    Some(&mut |handle| {
                                        view.frame = left_bridge.import(&device, handle);
                                        view.frame.is_some()
                                    })
                                )
                                .unwrap(),
                            RenderOutcome::Surface
                        ));
                        right.feed(if n % 2 == 0 { b"\rC" } else { b"\rD" });
                        let outcome = other
                            .render_with_surface(
                                &right.snapshot(),
                                &other_cfg,
                                false,
                                Some(&mut |h| {
                                    view.second = right_bridge.import(&device, h);
                                    view.second.is_some()
                                }),
                            )
                            .unwrap();
                        assert!(matches!(outcome, RenderOutcome::Surface));
                        cx.notify();
                    })
                    .unwrap();
                cx.update_window(handle.into(), |_, window, cx| {
                    window.draw(cx).clear(cx);
                    let image = window.render_to_image().unwrap();
                    if n == 0 {
                        initial_size = Some(image.dimensions());
                    } else if n == 120 {
                        assert_ne!(Some(image.dimensions()), initial_size);
                    }
                    if n % 40 == 0 || n == 239 {
                        assert_eq!(&image.get_pixel(120, 70).0[..3], &[255, 0, 0]);
                        assert_eq!(&image.get_pixel(520, 120).0[..3], &[0, 255, 0]);
                        assert_eq!(image.get_pixel(200, 120).0[2], 255);
                        assert!(image.get_pixel(0, 0).0[2] < 128);
                    }
                })
                .unwrap();
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
