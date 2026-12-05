//! Full-colour readback of the visual test's own GPUI window.
//! Reuses the same Windows Graphics Capture session as the game observer.

use super::*;
use anyhow::{ensure, Context as _};
use image::RgbaImage;

impl WindowCapture {
    /// QPC in the same 100-ns units as the presentation timestamp on a WGC frame.
    pub(crate) fn review_clock() -> anyhow::Result<i64> {
        let mut frequency = 0;
        unsafe { QueryPerformanceFrequency(&mut frequency)?; }
        Ok(qpc_time(frequency)?)
    }

    pub(crate) fn review_sample(&self) -> anyhow::Result<Option<(i64, RgbaImage)>> {
        ensure!(self.pid == std::process::id(), "capture must belong to this test process");
        let Some(frame) = self.next_frame()? else { return Ok(None) };
        let image = (|| -> anyhow::Result<_> {
            let timestamp = frame.SystemRelativeTime()?.Duration;
            Ok((timestamp, self.review_readback(&frame)?))
        })();
        frame.Close()?;
        image.map(Some)
    }

    pub(crate) fn review_frame(&self) -> anyhow::Result<Option<RgbaImage>> {
        ensure!(self.pid == std::process::id(), "capture must belong to this test process");
        let mut latest = None;
        for _ in 0..3 {
            let Some(frame) = self.next_frame()? else { break };
            if let Some(previous) = latest.replace(frame) {
                previous.Close()?;
            }
        }
        let Some(frame) = latest else { return Ok(None) };
        let image = self.review_readback(&frame);
        frame.Close()?;
        image.map(Some)
    }

    fn review_readback(&self, frame: &Direct3D11CaptureFrame) -> anyhow::Result<RgbaImage> {
        let size = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        let mut rect = RECT::default();
        unsafe {
            source.GetDesc(&mut desc);
            GetClientRect(self.hwnd, &mut rect)?;
        }
        let client = (rect.right - rect.left, rect.bottom - rect.top);
        let crop = client_crop(self.hwnd, client, size).unwrap_or(D3D11_BOX {
            left: 0,
            top: 0,
            right: size.Width.max(0) as u32,
            bottom: size.Height.max(0) as u32,
            front: 0,
            back: 1,
        });
        ensure!(
            crop.right <= desc.Width && crop.bottom <= desc.Height && desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM,
            "unexpected capture surface"
        );
        let (width, height) = (crop.right - crop.left, crop.bottom - crop.top);
        ensure!(width > 0 && height > 0, "empty capture surface");
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..desc
        };
        let mut staging = None;
        let mut image = RgbaImage::new(width, height);
        unsafe {
            self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
            let staging = staging.context("staging texture")?;
            self.immediate
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, &source, 0, Some(&crop));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.immediate.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let row_size = width as usize * 4;
            let pitch = mapped.RowPitch as usize;
            if mapped.pData.is_null() || pitch < row_size {
                self.immediate.Unmap(&staging, 0);
                anyhow::bail!("invalid mapped capture surface");
            }
            let buffer: &mut [u8] = &mut image;
            for (y, destination) in buffer.chunks_exact_mut(row_size).enumerate() {
                let src = std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(y * pitch), row_size);
                destination.copy_from_slice(src);
                for pixel in destination.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                    pixel[3] = 255;
                }
            }
            self.immediate.Unmap(&staging, 0);
        }
        Ok(image)
    }
}
