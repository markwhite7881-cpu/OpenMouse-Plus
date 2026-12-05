//! Pair short, freely made mouse turns with settled views of the foreground game.
//! Frames and per-stroke raw counts only live in memory during an explicit session.
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[cfg(windows)]
pub use win::observe;
#[cfg(windows)]
pub(crate) use win::{listening, raw_mouse, removed_mouse};

#[cfg(not(windows))]
pub fn observe(
    _exes: &[String],
    _device: &str,
    _cancelled: &AtomicBool,
    _on_pair: impl FnMut(&[u8], &[u8], i64, Duration) -> bool,
) -> Result<(), String> {
    Err("Automatic measurement needs Windows raw mouse input and window capture.".into())
}

#[cfg(any(windows, test))]
mod pairing {
    use std::time::{Duration, Instant};

    pub(super) const QUIET: Duration = Duration::from_millis(110);

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct Motion {
        epoch: u64,
        stroke: u64,
        // First and last report of this stroke, excluding the idle endpoints.
        first: Instant,
        last: Instant,
        settle_until: Instant,
        x: i64,
        travel_x: u64,
        travel_y: u64,
    }

    impl Motion {
        pub(super) fn new(now: Instant) -> Self {
            Self {
                epoch: 0,
                stroke: 0,
                first: now,
                last: now,
                settle_until: now,
                x: 0,
                travel_x: 0,
                travel_y: 0,
            }
        }

        pub(super) fn invalidate(&mut self, now: Instant, cooldown: Duration) {
            let epoch = self.epoch + 1;
            let settle_until = self.settle_until.max(now + cooldown);
            *self = Self {
                epoch,
                settle_until,
                ..Self::new(now)
            };
        }

        pub(super) fn movement(&mut self, now: Instant, dx: i32, dy: i32) {
            if self.stroke == 0 || now.duration_since(self.last) >= QUIET {
                self.stroke += 1;
                self.first = now;
                self.x = 0;
                self.travel_x = 0;
                self.travel_y = 0;
            }
            self.last = now;
            self.x += i64::from(dx);
            self.travel_x += u64::from(dx.unsigned_abs());
            self.travel_y += u64::from(dy.unsigned_abs());
        }

        pub(super) fn settled(self, now: Instant) -> bool {
            now >= self.settle_until && now.saturating_duration_since(self.last) >= QUIET
        }
    }

    struct Endpoint {
        frame: Vec<u8>,
        motion: Motion,
        time: Instant,
    }

    #[derive(Default)]
    pub(super) struct Pairing {
        anchor: Option<Endpoint>,
    }

    impl Pairing {
        /// Reject a readback raced by a new mouse report.
        pub(super) fn frame(
            &mut self,
            frame: Vec<u8>,
            before: Motion,
            after: Motion,
            begin: Instant,
            end: Instant,
            on_pair: &mut impl FnMut(&[u8], &[u8], i64, Duration) -> bool,
        ) -> bool {
            if before != after
                || !before.settled(begin)
                || end.duration_since(begin) > Duration::from_millis(90)
            {
                return false;
            }
            let current = Endpoint {
                frame,
                motion: after,
                time: end,
            };
            let finished = self.anchor.as_ref().is_some_and(|previous| {
                let m = current.motion;
                let duration = m.last.duration_since(m.first);
                // The quiet frames must immediately bracket exactly one stroke.
                // Total vertical travel (not just net Y) also rejects a pitch excursion.
                m.epoch == previous.motion.epoch
                    && m.stroke == previous.motion.stroke + 1
                    && m.first >= previous.time
                    && m.first.duration_since(previous.time) <= Duration::from_millis(180)
                    && end.duration_since(m.last) <= Duration::from_millis(250)
                    && !duration.is_zero()
                    && duration <= Duration::from_millis(1400)
                    && m.x.unsigned_abs() >= 3
                    && m.x.unsigned_abs() * 5 >= m.travel_x * 4
                    && m.travel_y <= 2.max(m.travel_x / 5)
                    && on_pair(&previous.frame, &current.frame, m.x, duration)
            });
            self.anchor = Some(current);
            finished
        }
    }
}

#[cfg(windows)]
mod win {
    use super::pairing::{Motion, Pairing, QUIET};
    use super::*;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Instant;
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::*,
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
            },
            WindowsAndMessaging::{
                GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
            },
        },
    };

    const WIDTH: i32 = 320;
    const HEIGHT: i32 = 180;
    const BUTTON_SETTLE: Duration = Duration::from_millis(550);
    static WINDOW: AtomicUsize = AtomicUsize::new(0);
    static TRACK: Mutex<Option<Track>> = Mutex::new(None);

    // Both capture backends use physical client pixels, even when the game
    // is on a monitor with a different display scale than the editor.
    struct CaptureDpiContext {
        previous: DPI_AWARENESS_CONTEXT,
    }

    impl CaptureDpiContext {
        fn enter() -> Self {
            let previous =
                unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            Self { previous }
        }
    }

    impl Drop for CaptureDpiContext {
        fn drop(&mut self) {
            if !self.previous.0.is_null() {
                unsafe {
                    SetThreadDpiAwarenessContext(self.previous);
                }
            }
        }
    }

    struct Track {
        device: String,
        handle: Option<usize>,
        window: usize,
        held: u16,
        motion: Motion,
    }

    struct Report<'a> {
        handle: usize,
        key: Option<&'a str>,
        relative: bool,
        dx: i32,
        dy: i32,
        flags: u16,
    }

    impl Track {
        fn report(&mut self, now: Instant, foreground: usize, report: Report<'_>) {
            if self.window == 0 {
                return;
            }
            let cooldown = if report.flags == 0 {
                QUIET
            } else {
                BUTTON_SETTLE
            };
            if foreground != self.window
                || report.key != Some(self.device.as_str())
                || !report.relative
                || self.handle.is_some_and(|h| h != report.handle)
            {
                self.motion.invalidate(now, cooldown);
                return;
            }
            if report.flags != 0 {
                // Raw input encodes five down/up pairs in bits 0..9.
                let downs = report.flags & 0x155;
                let ups = (report.flags >> 1) & 0x155;
                self.held = (self.held | downs) & !ups;
                self.motion.invalidate(now, cooldown);
            } else if self.held == 0 {
                // The device profile is keyed by VID:PID. Pin the first matching
                // moving handle so a second identical mouse cannot supply turns.
                self.handle = Some(report.handle);
                self.motion.movement(now, report.dx, report.dy);
            }
        }
    }

    pub(crate) fn listening() -> bool {
        WINDOW.load(Ordering::Acquire) != 0
    }

    pub(crate) fn raw_mouse(
        handle: usize,
        key: Option<&str>,
        relative: bool,
        dx: i32,
        dy: i32,
        flags: u16,
    ) {
        let Ok(mut lock) = TRACK.lock() else { return };
        let Some(t) = lock.as_mut() else { return };
        t.report(
            Instant::now(),
            unsafe { GetForegroundWindow() } as usize,
            Report {
                handle,
                key,
                relative,
                dx,
                dy,
                flags,
            },
        );
    }

    pub(crate) fn removed_mouse(handle: usize) {
        if let Ok(mut lock) = TRACK.lock() {
            if let Some(t) = lock.as_mut().filter(|t| t.handle == Some(handle)) {
                t.held = 0;
                t.handle = None;
                t.motion.invalidate(Instant::now(), QUIET);
            }
        }
    }

    // Own a shared reference to the existing RAWINPUT registration until after the gate closes.
    struct Session {
        _monitor: crate::active_mouse::Monitor,
    }

    impl Session {
        fn start(device: &str) -> Result<Self, String> {
            if !device.split_once(':').is_some_and(|(vid, pid)| {
                [vid, pid]
                    .iter()
                    .all(|v| v.len() == 4 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            }) {
                return Err("This mouse has no measurable USB VID:PID.".into());
            }
            let monitor = crate::active_mouse::Monitor::start()
                .map_err(|e| format!("Raw mouse input: {e}"))?;
            let mut lock = TRACK
                .lock()
                .map_err(|_| "Raw mouse listener unavailable.")?;
            if lock.is_some() {
                return Err("Another measurement is active.".into());
            }
            *lock = Some(Track {
                device: device.to_ascii_lowercase(),
                handle: None,
                window: 0,
                held: 0,
                motion: Motion::new(Instant::now()),
            });
            Ok(Self { _monitor: monitor })
        }

        fn reset(&self, window: usize) {
            let mut lock = TRACK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let t = lock.as_mut().expect("live measurement");
            t.window = window;
            t.held = 0;
            t.motion.invalidate(Instant::now(), QUIET);
            WINDOW.store(window, Ordering::Release);
        }

        fn snapshot(&self) -> Option<Motion> {
            let mut lock = TRACK.lock().ok()?;
            let t = lock.as_mut()?;
            // Handles buttons already held when the game acquired focus. Only
            // the instantaneous down bit of these five mouse buttons is queried.
            if t.held != 0
                || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
                    .iter()
                    .any(|&b| unsafe { GetAsyncKeyState(i32::from(b)) } < 0)
            {
                t.motion.invalidate(Instant::now(), BUTTON_SETTLE);
                None
            } else {
                Some(t.motion)
            }
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            let mut lock = TRACK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            WINDOW.store(0, Ordering::Release);
            *lock = None;
        }
    }

    fn matches_process(pid: u32, exes: &[String]) -> bool {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return false;
            }
            let mut path = vec![0u16; 32768];
            let mut length = path.len() as u32;
            let read = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
            CloseHandle(process);
            if read == 0 {
                return false;
            }
            let path = String::from_utf16_lossy(&path[..length as usize]);
            exes.iter().any(|expected| matches_path(&path, expected))
        }
    }

    pub(super) fn matches_path(process: &str, expected: &str) -> bool {
        let normalize = |s: &str| s.trim().replace('/', "\\").to_lowercase();
        let process = normalize(process);
        let expected = normalize(expected);
        if expected.is_empty() {
            return false;
        }
        let path = std::path::Path::new(&expected);
        if path.is_absolute() {
            // Custom paths select that installation, including another app with the same name.
            process.trim_start_matches(r"\\?\") == expected.trim_start_matches(r"\\?\")
        } else if expected.contains('\\') {
            // Some catalogs describe a path relative to the install directory.
            process.ends_with(&format!(r"\{expected}"))
        } else {
            process.rsplit('\\').next() == Some(&expected)
        }
    }

    fn foreground() -> (usize, u32) {
        unsafe {
            let window = GetForegroundWindow();
            let mut pid = 0;
            if !window.is_null() {
                GetWindowThreadProcessId(window, &mut pid);
            }
            (window as usize, pid)
        }
    }

    fn client_size(window: HWND) -> Option<(i32, i32)> {
        let mut rect = RECT::default();
        if unsafe { IsIconic(window) != 0 || GetClientRect(window, &mut rect) == 0 } {
            return None;
        }
        (rect.right >= WIDTH && rect.bottom >= HEIGHT).then_some((rect.right, rect.bottom))
    }

    /// Top-down BGRA DIB, reused across samples. Never use a desktop DC as the source.
    struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        old: HGDIOBJ,
        pixels: *mut u8,
    }

    impl Surface {
        fn new() -> Option<Self> {
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: WIDTH,
                    biHeight: -HEIGHT,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                };
                let mut pixels = null_mut();
                let bitmap =
                    CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
                if bitmap.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old = SelectObject(dc, bitmap);
                if old.is_null() || pixels.is_null() {
                    DeleteDC(dc);
                    DeleteObject(bitmap);
                    return None;
                }
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                Some(Self {
                    dc,
                    bitmap,
                    old,
                    pixels: pixels.cast(),
                })
            }
        }

        fn read(&self, window: HWND, size: (i32, i32)) -> Option<Vec<u8>> {
            unsafe {
                let src = GetDC(window);
                if src.is_null() {
                    return None;
                }
                let result = self.read_dc(src, size);
                ReleaseDC(window, src);
                result
            }
        }

        fn read_dc(&self, src: HDC, (width, height): (i32, i32)) -> Option<Vec<u8>> {
            unsafe {
                let copied = StretchBlt(
                    self.dc, 0, 0, WIDTH, HEIGHT, src, 0, 0, width, height, SRCCOPY,
                );
                let flushed = GdiFlush();
                if copied == 0 || flushed == 0 {
                    return None;
                }
                let bgra = std::slice::from_raw_parts(self.pixels, (WIDTH * HEIGHT * 4) as usize);
                Some(
                    bgra.chunks_exact(4)
                        .map(|px| {
                            ((29 * u16::from(px[0])
                                + 150 * u16::from(px[1])
                                + 77 * u16::from(px[2]))
                                >> 8) as u8
                        })
                        .collect(),
                )
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bitmap);
                DeleteDC(self.dc);
            }
        }
    }

    enum Frames {
        Wgc {
            capture: crate::turnscale_wgc::WindowCapture,
            missing_since: Option<Instant>,
        },
        Gdi(Surface),
    }

    enum Read {
        Ready(Vec<u8>),
        Pending,
        ChangedBackend,
    }

    impl Frames {
        fn gdi() -> Result<Self, String> {
            Surface::new()
                .map(Self::Gdi)
                .ok_or_else(|| "Could not create a window capture surface.".into())
        }

        fn new(window: usize) -> Result<Self, String> {
            match crate::turnscale_wgc::WindowCapture::new(window) {
                Ok(capture) => Ok(Self::Wgc {
                    capture,
                    missing_since: None,
                }),
                Err(_) => Self::gdi(),
            }
        }

        fn read(&mut self, window: HWND, size: (i32, i32), begin: Instant) -> Result<Read, String> {
            match self {
                Self::Gdi(surface) => Ok(surface
                    .read(window, size)
                    .map_or(Read::Pending, Read::Ready)),
                Self::Wgc {
                    capture,
                    missing_since,
                } => {
                    match capture.read(size, begin) {
                        Ok(Some(frame)) => {
                            *missing_since = None;
                            return Ok(Read::Ready(frame));
                        }
                        Ok(None)
                            if missing_since.get_or_insert(begin).elapsed()
                                < Duration::from_secs(2) =>
                        {
                            return Ok(Read::Pending);
                        }
                        _ => (),
                    }
                    *self = Self::gdi()?;
                    Ok(Read::ChangedBackend)
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn filters_mouse_identity_absolute_reports_foreground_and_ads_before_pairing() {
            let t = Instant::now();
            let elapsed = |ms| t + Duration::from_millis(ms);
            for disturbance in [
                "other VID:PID",
                "same VID:PID, other mouse",
                "unknown",
                "absolute",
                "focus",
                "ADS",
            ] {
                let mut track = Track {
                    device: "1234:abcd".into(),
                    handle: None,
                    window: 11,
                    held: 0,
                    motion: Motion::new(t),
                };
                let make = || Report {
                    handle: 1,
                    key: Some("1234:abcd"),
                    relative: true,
                    dx: 40,
                    dy: 0,
                    flags: 0,
                };
                let mut pairing = Pairing::default();
                let mut reject = |_: &[u8], _: &[u8], _, _| panic!("paired across {disturbance}");
                pairing.frame(
                    vec![0],
                    track.motion,
                    track.motion,
                    elapsed(120),
                    elapsed(122),
                    &mut reject,
                );
                track.report(elapsed(160), 11, make());
                let mut event = make();
                let mut window = 11;
                match disturbance {
                    "other VID:PID" => event.key = Some("abcd:1234"),
                    "same VID:PID, other mouse" => event.handle = 2,
                    "unknown" => event.key = None,
                    "absolute" => event.relative = false,
                    "focus" => window = 42,
                    _ => event.flags = 4, // raw right button down
                }
                track.report(elapsed(175), window, event);
                assert_eq!(track.handle, Some(1));
                let after_disturbance = track.motion;
                track.report(elapsed(185), 11, make());
                if disturbance == "ADS" {
                    assert!(after_disturbance == track.motion);
                    track.report(elapsed(190), 11, Report { flags: 8, ..make() });
                    assert_eq!(track.held, 0);
                    assert!(!track.motion.settled(elapsed(400)));
                }
                pairing.frame(
                    vec![1],
                    track.motion,
                    track.motion,
                    elapsed(310),
                    elapsed(312),
                    &mut reject,
                );
            }
        }

        #[test]
        fn restricts_explicit_paths_and_matches_catalog_names() {
            let process = r"C:\Games\Install\bin\Shooter.EXE";
            assert!(matches_path(process, "Shooter.exe"));
            assert!(matches_path(process, "c:/GAMES/install/BIN/shooter.exe"));
            assert!(matches_path(process, "bin/shooter.exe"));
            assert!(!matches_path(process, r"D:\Elsewhere\Shooter.exe"));
            assert!(!matches_path(process, "hooter.exe"));
        }

        #[test]
        fn reads_owned_native_gdi_surface_as_top_down_grayscale() {
            // Feed an in-memory GDI DC through the same stretch, flush and conversion
            // that read() applies to the client DC. No visible window or real mouse.
            let source = Surface::new().expect("source DIB");
            let target = Surface::new().expect("target DIB");
            let source_pixels = unsafe {
                std::slice::from_raw_parts_mut(source.pixels, (WIDTH * HEIGHT * 4) as usize)
            };
            for (i, p) in source_pixels.chunks_exact_mut(4).enumerate() {
                // Only the top-left quarter will be scaled up by read_dc().
                let row = i / WIDTH as usize;
                let col = i % WIDTH as usize;
                let color = if row >= HEIGHT as usize / 4 {
                    [0, 255, 0, 0]
                } else if col >= WIDTH as usize / 4 {
                    [255, 0, 0, 0]
                } else {
                    [0, 0, 255, 0]
                };
                p.copy_from_slice(&color);
            }
            let frame = target.read_dc(source.dc, (WIDTH / 2, HEIGHT / 2)).unwrap();
            assert_eq!(frame.len(), 320 * 180);
            assert_eq!(
                (
                    frame[10 * 320 + 10],
                    frame[10 * 320 + 270],
                    frame[150 * 320 + 10]
                ),
                (76, 28, 149)
            );
        }
    }

    pub fn observe(
        exes: &[String],
        device: &str,
        cancelled: &AtomicBool,
        mut on_pair: impl FnMut(&[u8], &[u8], i64, Duration) -> bool,
    ) -> Result<(), String> {
        if exes.iter().all(|s| s.trim().is_empty()) {
            return Err("This game has no executable to observe.".into());
        }
        let _dpi_context = CaptureDpiContext::enter();
        let session = Session::start(device)?;
        let deadline = Instant::now() + Duration::from_secs(180);
        let mut owner = (0, 0);
        let mut matched = false;
        let mut context = None;
        let mut frames = None;
        let mut pair = Pairing::default();
        while Instant::now() < deadline {
            if cancelled.load(Ordering::Acquire) {
                return Err("Measurement cancelled.".into());
            }
            let front = foreground();
            if front != owner {
                owner = front;
                matched = front.0 != 0 && front.1 != 0 && matches_process(front.1, exes);
            }
            let window = front.0 as HWND;
            let next = matched
                .then(|| client_size(window))
                .flatten()
                .map(|size| (front, size));
            if next != context {
                session.reset(0);
                pair = Pairing::default();
                // Release the window-bound capture as soon as focus or size changes.
                frames = None;
                if let Some((id, _)) = next {
                    frames = Some(Frames::new(id.0)?);
                    session.reset(id.0);
                }
                context = next;
            }
            if let (Some((_, size)), Some(source)) = (context, frames.as_mut()) {
                let begin = Instant::now();
                if let Some(before) = session.snapshot().filter(|m| m.settled(begin)) {
                    let current = || foreground() == front && client_size(window) == Some(size);
                    let read = if current() {
                        Some(source.read(window, size, begin)?)
                    } else {
                        None
                    };
                    if read.is_none() || !current() {
                        session.reset(0);
                        context = None;
                        frames = None;
                        pair = Pairing::default();
                    } else {
                        match read {
                            Some(Read::Ready(frame)) => {
                                if let Some(after) = session.snapshot() {
                                    if !cancelled.load(Ordering::Acquire)
                                        && pair.frame(
                                            frame,
                                            before,
                                            after,
                                            begin,
                                            Instant::now(),
                                            &mut on_pair,
                                        )
                                    {
                                        return Ok(());
                                    }
                                }
                            }
                            Some(Read::ChangedBackend) => {
                                session.reset(front.0);
                                pair = Pairing::default();
                            }
                            _ => (),
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(if matched { 24 } else { 75 }));
        }
        Err("Measurement timed out. A visible, capturable game view and several short horizontal hip-fire turns are needed.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::pairing::{Motion, Pairing, QUIET};
    use std::time::{Duration, Instant};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn emits_signed_counts_and_actual_motion_time_once_per_settled_turn() {
        let t = Instant::now();
        let mut motion = Motion::new(t);
        let mut pair = Pairing::default();
        let mut actual = Vec::new();
        let mut callback = |a: &[u8], b: &[u8], x, duration| {
            actual.push((a[0], b[0], x, duration));
            false
        };
        pair.frame(
            vec![10],
            motion,
            motion,
            t + ms(115),
            t + ms(118),
            &mut callback,
        );
        motion.movement(t + ms(148), -25, 0);
        motion.movement(t + ms(170), -40, 1);
        // No endpoint before the game had time to render the last input.
        pair.frame(
            vec![11],
            motion,
            motion,
            t + ms(220),
            t + ms(224),
            &mut callback,
        );
        pair.frame(
            vec![12],
            motion,
            motion,
            t + ms(289),
            t + ms(292),
            &mut callback,
        );
        pair.frame(
            vec![13],
            motion,
            motion,
            t + ms(310),
            t + ms(312),
            &mut callback,
        );
        motion.movement(t + ms(349), 35, -1);
        motion.movement(t + ms(379), 34, 1);
        pair.frame(
            vec![14],
            motion,
            motion,
            t + ms(493),
            t + ms(495),
            &mut callback,
        );
        assert_eq!(actual, [(10, 12, -65, ms(22)), (13, 14, 69, ms(30))]);
    }

    #[test]
    fn drops_interrupted_vertical_reversed_and_unobserved_strokes() {
        let t = Instant::now();
        for reason in [
            "focus/button/device",
            "pitch",
            "reverse",
            "two turns",
            "stale anchor",
            "single packet",
            "readback race",
        ] {
            let mut motion = Motion::new(t);
            let mut pair = Pairing::default();
            let mut reject = |_: &[u8], _: &[u8], _, _| panic!("accepted {reason}");
            pair.frame(
                vec![0],
                motion,
                motion,
                t + ms(120),
                t + ms(123),
                &mut reject,
            );
            let start = if reason == "stale anchor" { 510 } else { 150 };
            motion.movement(t + ms(start), 50, 0);
            match reason {
                "focus/button/device" => motion.invalidate(t + ms(start + 5), QUIET),
                "pitch" => motion.movement(t + ms(start + 10), 30, -45),
                "reverse" => motion.movement(t + ms(start + 10), -40, 0),
                "two turns" => motion.movement(t + ms(start + 130), 20, 0),
                "single packet" => (),
                _ => motion.movement(t + ms(start + 10), 15, 0),
            }
            let end = if reason == "two turns" {
                start + 255
            } else {
                start + 130
            };
            let before = motion;
            if reason == "readback race" {
                motion.movement(t + ms(end + 1), 1, 0);
            }
            pair.frame(
                vec![1],
                before,
                motion,
                t + ms(end),
                t + ms(end + 4),
                &mut reject,
            );
        }
    }
}
