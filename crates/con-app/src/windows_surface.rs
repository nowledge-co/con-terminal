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

pub(super) fn import(device: &ID3D11Device, borrowed: usize) -> Option<gpui::D3d11Surface> {
    let mut opened: Option<ID3D11Texture2D> = None;
    unsafe { device.OpenSharedResource(HANDLE(borrowed as *mut _), &mut opened) }.ok()?;
    let source = opened?;
    let mutex = source.cast::<IDXGIKeyedMutex>().ok()?;
    // A timeout is a positive status, but grants no ownership.
    if unsafe { (mutex.vtable().AcquireSync)(mutex.as_raw(), 1, 0) }.0 != 0 {
        return None;
    }
    let frame = gpui::D3d11Surface::snapshot(device, &source);
    unsafe { mutex.ReleaseSync(0) }.ok()?;
    frame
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
    #[ignore = "requires two D3D11 devices on one hardware adapter"]
    fn gpu_probe() -> anyhow::Result<()> {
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
        let device = device.unwrap();
        let config = RendererConfig {
            initial_width: 639,
            initial_height: 321,
            ..Default::default()
        };
        let mut renderer = Renderer::new(&config)?;
        let (cols, rows) = renderer.grid_for_dimensions(&config);
        let screen = VtScreen::new(cols, rows, None)?;
        let mut retained = Vec::new();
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
                        frame = import(&device, handle);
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
                    last = import(&device, handle);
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
        Ok(())
    }
}
