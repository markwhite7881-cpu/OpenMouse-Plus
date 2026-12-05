//! Windows Graphics Capture of the selected game window. The observer owns the
//! session, frame pool and immediate context on its thread for one window only.
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::{factory, Interface, Result as WinResult};
use windows::Graphics::{
    Capture::{
        Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
        GraphicsCaptureSession,
    },
    DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    SizeInt32,
};
use windows::Win32::{
    Foundation::{E_FAIL, E_NOINTERFACE, HMODULE, HWND, POINT, RECT, RPC_E_CHANGED_MODE},
    Graphics::{
        Direct3D::D3D_DRIVER_TYPE_HARDWARE,
        Direct3D11::*,
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Dxgi::{
            Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
            IDXGIDevice, DXGI_ERROR_WAS_STILL_DRAWING,
        },
        Gdi::ClientToScreen,
    },
    System::{
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED,
        },
    },
    UI::{
        HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        WindowsAndMessaging::{
            GetClientRect, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
        },
    },
};

const WIDTH: usize = 320;
const HEIGHT: usize = 180;
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const WAIT: Duration = Duration::from_millis(45);

struct Apartment {
    initialized: bool,
    // RoUninitialize must run on the thread that called RoInitialize.
    _thread: PhantomData<Rc<()>>,
}

impl Apartment {
    fn new() -> WinResult<Self> {
        let initialized = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => true,
            Err(e) if e.code() == RPC_E_CHANGED_MODE => false,
            Err(e) => return Err(e),
        };
        Ok(Self {
            initialized,
            _thread: PhantomData,
        })
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { RoUninitialize() };
        }
    }
}

// Coordinates are physical pixels. The extended frame normally matches WGC.
// Some window styles include the entire window rectangle instead.
fn crop_in(bounds: RECT, client: RECT, frame: SizeInt32) -> Option<D3D11_BOX> {
    if bounds.right - bounds.left != frame.Width
        || bounds.bottom - bounds.top != frame.Height
        || client.left < bounds.left
        || client.top < bounds.top
        || client.right > bounds.right
        || client.bottom > bounds.bottom
        || client.right <= client.left
        || client.bottom <= client.top
    {
        return None;
    }
    Some(D3D11_BOX {
        left: (client.left - bounds.left) as u32,
        top: (client.top - bounds.top) as u32,
        front: 0,
        right: (client.right - bounds.left) as u32,
        bottom: (client.bottom - bounds.top) as u32,
        back: 1,
    })
}

fn client_crop(hwnd: HWND, expected: (i32, i32), frame: SizeInt32) -> Option<D3D11_BOX> {
    unsafe {
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if old.0.is_null() {
            return None;
        }
        let result = (|| {
            let mut local = RECT::default();
            GetClientRect(hwnd, &mut local).ok()?;
            let mut start = POINT {
                x: local.left,
                y: local.top,
            };
            let mut end = POINT {
                x: local.right,
                y: local.bottom,
            };
            if !ClientToScreen(hwnd, &mut start).as_bool()
                || !ClientToScreen(hwnd, &mut end).as_bool()
                || (end.x - start.x, end.y - start.y) != expected
            {
                return None;
            }
            let client = RECT {
                left: start.x,
                top: start.y,
                right: end.x,
                bottom: end.y,
            };
            let mut bounds = RECT::default();
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut bounds).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok()
            {
                if let Some(crop) = crop_in(bounds, client, frame) {
                    return Some(crop);
                }
            }
            GetWindowRect(hwnd, &mut bounds).ok()?;
            crop_in(bounds, client, frame)
        })();
        SetThreadDpiAwarenessContext(old);
        result
    }
}

fn qpc_time(frequency: i64) -> WinResult<i64> {
    let mut ticks = 0;
    unsafe {
        QueryPerformanceCounter(&mut ticks)?;
    }
    Ok(((i128::from(ticks) * 10_000_000) / i128::from(frequency)) as i64)
}

fn fresh(timestamp: i64, requested: i64, now: i64) -> bool {
    timestamp > requested && timestamp <= now
}

fn await_presentation(
    timestamp: i64,
    requested: i64,
    frequency: i64,
    deadline: Instant,
) -> WinResult<bool> {
    // DWM can deliver the surface several milliseconds before its predicted
    // presentation timestamp. Keep that frame until its timestamp is observable
    // within this same quiet-input interval.
    while Instant::now() < deadline {
        let now = qpc_time(frequency)?;
        if fresh(timestamp, requested, now) {
            return Ok(true);
        }
        if timestamp <= requested {
            return Ok(false);
        }
        let ahead_in_ticks = (i128::from(timestamp) - i128::from(now)) as u128;
        if ahead_in_ticks
            > deadline
                .saturating_duration_since(Instant::now())
                .as_nanos()
                / 100
        {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_nanos(ahead_in_ticks as u64 * 100));
    }
    Ok(false)
}

fn mip_level(width: u32, height: u32) -> u32 {
    let ratio = (width / WIDTH as u32).min(height / HEIGHT as u32);
    ratio.max(1).ilog2()
}

fn quarter_sample(index: usize, quarter: usize, src: usize, dst: usize) -> usize {
    ((index * 4 + quarter) * src / (dst * 4)).min(src - 1)
}

fn luminance(bgra: &[u8]) -> u32 {
    (29 * u32::from(bgra[0]) + 150 * u32::from(bgra[1]) + 77 * u32::from(bgra[2])) >> 8
}

fn downsample(data: &[u8], pitch: usize, width: usize, height: usize) -> Vec<u8> {
    let columns: [(usize, usize); WIDTH] = std::array::from_fn(|x| {
        (
            4 * quarter_sample(x, 1, width, WIDTH),
            4 * quarter_sample(x, 3, width, WIDTH),
        )
    });
    let mut result = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        let top = &data[quarter_sample(y, 1, height, HEIGHT) * pitch..];
        let bottom = &data[quarter_sample(y, 3, height, HEIGHT) * pitch..];
        for &(x1, x2) in &columns {
            let total = luminance(&top[x1..])
                + luminance(&top[x2..])
                + luminance(&bottom[x1..])
                + luminance(&bottom[x2..]);
            result.push(((total + 2) / 4) as u8);
        }
    }
    result
}

struct Readback {
    client: (u32, u32),
    level: u32,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
}

impl Readback {
    fn new(device: &ID3D11Device, width: u32, height: u32) -> WinResult<Self> {
        let level = mip_level(width, height);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: level + 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            CPUAccessFlags: 0,
        };
        let mut texture = None;
        let mut view = None;
        let mut staging = None;
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.ok_or(E_FAIL)?;
            device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: width >> level,
                Height: height >> level,
                MipLevels: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                MiscFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..desc
            };
            device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
            Ok(Self {
                client: (width, height),
                level,
                texture,
                view: view.ok_or(E_FAIL)?,
                staging: staging.ok_or(E_FAIL)?,
            })
        }
    }

    fn read(
        &self,
        immediate: &ID3D11DeviceContext,
        source: &ID3D11Texture2D,
        crop: &D3D11_BOX,
        deadline: Instant,
    ) -> WinResult<Option<Vec<u8>>> {
        unsafe {
            immediate.CopySubresourceRegion(&self.texture, 0, 0, 0, 0, source, 0, Some(crop));
            if self.level > 0 {
                immediate.GenerateMips(&self.view);
            }
            immediate.CopySubresourceRegion(
                &self.staging,
                0,
                0,
                0,
                0,
                &self.texture,
                self.level,
                None,
            );
            immediate.Flush();
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            loop {
                match immediate.Map(
                    &self.staging,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut mapped),
                ) {
                    Ok(()) => break,
                    Err(e) if e.code() == DXGI_ERROR_WAS_STILL_DRAWING => {
                        if Instant::now() >= deadline {
                            return Ok(None);
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) => return Err(e),
                }
            }
            let width = (self.client.0 >> self.level) as usize;
            let height = (self.client.1 >> self.level) as usize;
            let pitch = mapped.RowPitch as usize;
            let result = if !mapped.pData.is_null() && pitch >= width * 4 {
                // Only read valid bytes through the final row, while staging is owned and mapped.
                let bytes = std::slice::from_raw_parts(
                    mapped.pData.cast(),
                    (height - 1) * pitch + width * 4,
                );
                Some(downsample(bytes, pitch, width, height))
            } else {
                None
            };
            immediate.Unmap(&self.staging, 0);
            Ok(result)
        }
    }
}

pub(crate) struct WindowCapture {
    hwnd: HWND,
    pid: u32,
    frequency: i64,
    size: SizeInt32,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    device: ID3D11Device,
    direct: IDirect3DDevice,
    immediate: ID3D11DeviceContext,
    readback: Option<Readback>,
    // Released after all WinRT objects.
    _apartment: Apartment,
}

impl WindowCapture {
    pub(crate) fn new(window: usize) -> Result<Self, String> {
        Self::open(HWND(window as _)).map_err(|e| e.to_string())
    }

    fn open(hwnd: HWND) -> WinResult<Self> {
        let apartment = Apartment::new()?;
        let mut pid = 0;
        let mut frequency = 0;
        let mut device = None;
        let mut immediate = None;
        unsafe {
            if hwnd.0.is_null()
                || GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
                || !GraphicsCaptureSession::IsSupported()?
            {
                return Err(E_FAIL.into());
            }
            QueryPerformanceFrequency(&mut frequency)?;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut immediate),
            )?;
        }
        let device = device.ok_or(E_FAIL)?;
        let immediate = immediate.ok_or(E_FAIL)?;
        let multithread: ID3D11Multithread = immediate.cast()?;
        unsafe {
            let _ = multithread.SetMultithreadProtected(true);
        }
        let dxgi: IDXGIDevice = device.cast()?;
        let direct: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&direct, PIXEL_FORMAT, 2, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        // Old systems lack these interfaces. Secondary-window capture is opt-in.
        for setting in [
            session.SetIncludeSecondaryWindows(false),
            session.SetIsCursorCaptureEnabled(false),
        ] {
            if let Err(e) = setting {
                if e.code() != E_NOINTERFACE {
                    return Err(e);
                }
            }
        }
        session.StartCapture()?;
        Ok(Self {
            hwnd,
            pid,
            frequency,
            size,
            session,
            pool,
            device,
            direct,
            immediate,
            readback: None,
            _apartment: apartment,
        })
    }

    fn active(&self) -> bool {
        let mut pid = 0;
        unsafe {
            GetForegroundWindow() == self.hwnd
                && !IsIconic(self.hwnd).as_bool()
                && GetWindowThreadProcessId(self.hwnd, Some(&mut pid)) != 0
                && pid == self.pid
        }
    }

    pub(crate) fn read(
        &mut self,
        client_size: (i32, i32),
        begin: Instant,
    ) -> Result<Option<(Vec<u8>, Instant)>, String> {
        if !self.active() {
            return Ok(None);
        }
        let image = self
            .read_fresh(client_size, begin)
            .map_err(|e| e.to_string())?;
        if !self.active() {
            return Ok(None);
        }
        Ok(image)
    }

    fn read_fresh(
        &mut self,
        client: (i32, i32),
        begin: Instant,
    ) -> WinResult<Option<(Vec<u8>, Instant)>> {
        let deadline = begin + WAIT;
        // Even a pending frame with a future presentation time may already have
        // been produced before our request. Empty the pool first.
        while let Some(queued) = self.next_frame()? {
            queued.Close()?;
            if Instant::now() >= deadline {
                return Ok(None);
            }
        }
        // SystemRelativeTime and QPC use the same monotonic time base.
        let origin = Instant::now();
        let requested = qpc_time(self.frequency)?;
        let calibrated = Instant::now();
        // Both clocks use QPC on Windows. Limit skew if the capture thread
        // was descheduled during the clock correlation.
        if calibrated.duration_since(origin) > Duration::from_millis(1) {
            return Ok(None);
        }
        let origin = origin + calibrated.duration_since(origin) / 2;
        while Instant::now() < deadline {
            let Some(frame) = self.next_frame()? else {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            };
            let size = frame.ContentSize()?;
            if size != self.size {
                frame.Close()?;
                if size.Width > 0 && size.Height > 0 {
                    self.pool.Recreate(&self.direct, PIXEL_FORMAT, 2, size)?;
                    self.size = size;
                }
                return Ok(None);
            }
            let timestamp = frame.SystemRelativeTime()?.Duration;
            if !await_presentation(timestamp, requested, self.frequency, deadline)? {
                frame.Close()?;
                continue;
            }
            let presented = origin + Duration::from_nanos((timestamp - requested) as u64 * 100);
            let image = self.read_client(&frame, client, deadline);
            frame.Close()?;
            return Ok(image?.map(|pixels| (pixels, presented)));
        }
        Ok(None)
    }

    fn next_frame(&self) -> WinResult<Option<Direct3D11CaptureFrame>> {
        match self.pool.TryGetNextFrame() {
            Ok(frame) => Ok(Some(frame)),
            // WinRT returns S_OK and a null object for an empty pool.
            Err(e) if e.code().0 == 0 => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn read_client(
        &mut self,
        frame: &Direct3D11CaptureFrame,
        client: (i32, i32),
        deadline: Instant,
    ) -> WinResult<Option<Vec<u8>>> {
        let Some(crop) = client_crop(self.hwnd, client, self.size) else {
            return Ok(None);
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe {
            source.GetDesc(&mut desc);
        }
        if crop.right > desc.Width
            || crop.bottom > desc.Height
            || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
        {
            return Ok(None);
        }
        let size = (crop.right - crop.left, crop.bottom - crop.top);
        if self.readback.as_ref().is_none_or(|r| r.client != size) {
            self.readback = Some(Readback::new(&self.device, size.0, size.1)?);
        }
        self.readback
            .as_ref()
            .unwrap()
            .read(&self.immediate, &source, &crop, deadline)
    }
}

impl Drop for WindowCapture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
#[path = "app/visual_capture.rs"]
pub(crate) mod visual_capture;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_decorations_on_negative_coordinate_monitors() {
        let bounds = RECT {
            left: -1930,
            top: -12,
            right: -10,
            bottom: 1068,
        };
        let client = RECT {
            left: -1928,
            top: 20,
            right: -12,
            bottom: 1066,
        };
        let frame = SizeInt32 {
            Width: 1920,
            Height: 1080,
        };
        let crop = crop_in(bounds, client, frame).unwrap();
        assert_eq!(
            (crop.left, crop.top, crop.right, crop.bottom),
            (2, 32, 1918, 1078)
        );
        assert!(crop_in(
            bounds,
            client,
            SizeInt32 {
                Width: 1919,
                Height: 1080
            }
        )
        .is_none());
        assert!(crop_in(bounds, RECT { top: -13, ..client }, frame).is_none());
    }

    #[test]
    fn downsample_respects_pitch_and_bgra() {
        let (w, h, pitch) = (WIDTH * 2, HEIGHT * 2, WIDTH * 8 + 16);
        let mut bytes = vec![255; h * pitch];
        for y in 0..h {
            for x in 0..w {
                let p = y * pitch + x * 4;
                bytes[p..p + 4].copy_from_slice(if y % 2 == 0 {
                    &[255, 0, 0, 0]
                } else if x % 2 == 0 {
                    &[0, 0, 255, 0]
                } else {
                    &[0, 255, 0, 0]
                });
            }
        }
        let result = downsample(&bytes, pitch, w, h);
        assert_eq!(result.len(), WIDTH * HEIGHT);
        let expected = ((28u32 + 28 + 76 + 149 + 2) / 4) as u8;
        assert!(result.iter().all(|&v| v == expected));
        assert_eq!(mip_level(3840, 2160), 3);
        assert_eq!(mip_level(1920, 1080), 2);
        assert_eq!(mip_level(320, 240), 0);
    }

    #[test]
    fn queued_and_future_qpc_timestamps_are_rejected() {
        assert!(!fresh(900, 1000, 1010));
        assert!(!fresh(1000, 1000, 1010));
        assert!(fresh(1001, 1000, 1010));
        assert!(fresh(1010, 1000, 1010));
        assert!(!fresh(1011, 1000, 1010));
    }

    #[test]
    fn holds_early_frame_until_presented_and_rejects_timestamps_beyond_deadline() {
        let mut frequency = 0;
        unsafe {
            QueryPerformanceFrequency(&mut frequency).unwrap();
        }
        let now = qpc_time(frequency).unwrap();
        assert!(!await_presentation(
            now + 10_000_000,
            now,
            frequency,
            Instant::now() + Duration::from_millis(10)
        )
        .unwrap());
        let requested = qpc_time(frequency).unwrap();
        let predicted = requested + 30_000;
        assert!(await_presentation(
            predicted,
            requested,
            frequency,
            Instant::now() + Duration::from_secs(1)
        )
        .unwrap());
        assert!(qpc_time(frequency).unwrap() >= predicted);
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop with Windows Graphics Capture"]
    fn captures_test_window_client() {
        use std::sync::mpsc;
        use windows::core::w;
        use windows::Win32::Graphics::Gdi::{
            FillRect, GdiFlush, GetDC, GetStockObject, ReleaseDC, UpdateWindow, BLACK_BRUSH,
            HBRUSH, WHITE_BRUSH,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, ShowWindow, MSG,
            PM_REMOVE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_OVERLAPPEDWINDOW,
        };
        let (ready, window) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        // All drawing and messages belong to this non-activating test window.
        let painter = std::thread::spawn(move || unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("OpenMouse capture test"),
                WS_OVERLAPPEDWINDOW,
                60,
                60,
                810,
                505,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = UpdateWindow(hwnd);
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect).unwrap();
            let white = HBRUSH(GetStockObject(WHITE_BRUSH).0);
            let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
            ready
                .send((hwnd.0 as usize, (rect.right, rect.bottom)))
                .unwrap();
            let mut toggle = false;
            while matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                let dc = GetDC(Some(hwnd));
                FillRect(dc, &rect, white);
                FillRect(
                    dc,
                    &RECT {
                        left: rect.right / 2,
                        bottom: rect.bottom / 2,
                        ..rect
                    },
                    black,
                );
                FillRect(
                    dc,
                    &RECT {
                        top: rect.bottom / 2,
                        right: rect.right / 2,
                        ..rect
                    },
                    black,
                );
                if toggle {
                    FillRect(
                        dc,
                        &RECT {
                            left: 80,
                            top: 80,
                            right: 100,
                            bottom: 100,
                        },
                        black,
                    );
                }
                toggle = !toggle;
                let _ = GdiFlush();
                ReleaseDC(Some(hwnd), dc);
                std::thread::sleep(Duration::from_millis(12));
            }
            DestroyWindow(hwnd).unwrap();
        });
        let (hwnd, size) = window.recv_timeout(Duration::from_secs(5)).unwrap();
        let mut capture = WindowCapture::new(hwnd).unwrap();
        if !capture.active() {
            assert!(capture.read(size, Instant::now()).unwrap().is_none());
        }
        let until = Instant::now() + Duration::from_secs(4);
        let mut verified = false;
        let mut frames = 0;
        let mut requests = 0;
        let mut pixels = [0; 4];
        while Instant::now() < until && !verified {
            requests += 1;
            // Exercise the same capture path without taking foreground focus.
            let begin = Instant::now();
            if let Some((img, presented)) = capture.read_fresh(size, begin).unwrap() {
                assert!((begin..=Instant::now()).contains(&presented));
                assert_eq!(img.len(), WIDTH * HEIGHT);
                let sample = |x, y| img[y * WIDTH + x];
                frames += 1;
                pixels = [
                    sample(2, 2),
                    sample(WIDTH - 3, 2),
                    sample(2, HEIGHT - 3),
                    sample(WIDTH - 3, HEIGHT - 3),
                ];
                verified = matches!(pixels, [241..=255, 0..=14, 0..=14, 241..=255]);
            }
        }
        let geometry = (
            capture.size,
            size,
            client_crop(capture.hwnd, size, capture.size),
            capture.readback.is_some(),
        );
        drop(capture);
        drop(stop);
        painter.join().unwrap();
        assert!(
            verified,
            "Did not receive the test pattern after {requests} requests, {frames} fresh frames, last corners {pixels:?}, geometry {geometry:?}"
        );
    }
}
