//! Pair raw horizontal motion with timed or settled views of the foreground game.
//! Frames and per-stroke raw counts only live in memory during measurement.
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub(crate) struct CaptureStatus {
    pub window: bool,
    pub mouse: bool,
    pub frames: u32,
    pub pairs: u32,
}

#[cfg(windows)]
pub use win::observe;
#[cfg(windows)]
pub(crate) use win::{listening, raw_mouse, removed_mouse};

#[cfg(not(windows))]
pub fn observe(
    _exes: &[String],
    _device: &str,
    _foreground_pid: Option<u32>,
    _cancelled: &AtomicBool,
    _on_status: impl FnMut(CaptureStatus),
    _on_pair: impl FnMut(&[u8], &[u8], i64, Duration, bool) -> bool,
) -> Result<(), String> {
    Err("Automatic measurement needs Windows raw mouse input and window capture.".into())
}

#[cfg(any(windows, test))]
mod pairing {
    use std::collections::VecDeque;
    use std::ops::{Range, RangeInclusive};
    use std::time::{Duration, Instant};

    pub(super) const QUIET: Duration = Duration::from_millis(110);
    const MAX_LAG_MS: u64 = 80;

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

        pub(super) fn same_epoch(self, other: Self) -> bool {
            self.epoch == other.epoch
        }
    }

    struct Endpoint {
        frame: Vec<u8>,
        motion: Motion,
        time: Instant,
    }

    impl Endpoint {
        fn immediately_precedes(&self, m: Motion) -> bool {
            m.epoch == self.motion.epoch
                && m.stroke == self.motion.stroke + 1
                && m.first >= self.time
                && m.first.duration_since(self.time) <= Duration::from_millis(180)
        }
    }

    #[derive(Clone, Copy)]
    struct Position {
        time: Instant,
        x: i64,
        travel_x: u64,
        travel_y: u64,
    }

    /// At most 440 scalar snapshots even with an 8 kHz mouse. At every
    /// stored point the counters include all packets since the stroke started.
    #[derive(Default)]
    pub(super) struct History(VecDeque<Position>);

    impl History {
        pub(super) fn clear(&mut self) {
            self.0.clear();
        }

        pub(super) fn record(&mut self, m: Motion) {
            if m.last < m.settle_until {
                return;
            }
            if let Some(last) = self.0.back() {
                let gap = m.last.duration_since(last.time);
                if gap < Duration::from_millis(1) {
                    return;
                }
                if gap > Duration::from_millis(20) {
                    self.clear();
                }
            }
            while self
                .0
                .front()
                .is_some_and(|p| m.last.duration_since(p.time) >= Duration::from_millis(440))
            {
                self.0.pop_front();
            }
            self.0.push_back(Position {
                time: m.last,
                x: m.x,
                travel_x: m.travel_x,
                travel_y: m.travel_y,
            });
        }

        fn at(&self, at: Instant) -> Option<f64> {
            let i = self.0.partition_point(|p| p.time <= at);
            let a = self.0.get(i.checked_sub(1)?)?;
            match self.0.get(i) {
                Some(b) => {
                    let fraction = at.duration_since(a.time).as_secs_f64()
                        / b.time.duration_since(a.time).as_secs_f64();
                    Some(a.x as f64 + (b.x - a.x) as f64 * fraction)
                }
                None if at.duration_since(a.time) <= Duration::from_millis(2) => Some(a.x as f64),
                None => None,
            }
        }

        pub(super) fn counts(&self, start: Instant, end: Instant) -> Option<i64> {
            let earliest = start.checked_sub(Duration::from_millis(MAX_LAG_MS))?;
            let a = self.0.get(
                self.0
                    .partition_point(|p| p.time <= earliest)
                    .checked_sub(1)?,
            )?;
            let b = self
                .0
                .get(self.0.partition_point(|p| p.time <= end).checked_sub(1)?)?;
            let travel = b.travel_x - a.travel_x;
            if start >= end
                || (b.x - a.x).unsigned_abs() * 100 < travel * 97
                || b.travel_y - a.travel_y > 2.max(travel / 5)
            {
                return None;
            }
            // Reject a speed transition even if it happens well inside the
            // interval where shifting both endpoints could otherwise hide it.
            let mut cursor = earliest;
            let mut slow = f64::INFINITY;
            let mut fast: f64 = 0.;
            while cursor + Duration::from_millis(32) <= end {
                let displacement =
                    (self.at(cursor + Duration::from_millis(32))? - self.at(cursor)?).abs();
                slow = slow.min(displacement);
                fast = fast.max(displacement);
                cursor += Duration::from_millis(12);
            }
            if slow < 2. || fast > slow * 1.55 + 1. {
                return None;
            }
            // WGC timestamps are presentations, not game input times. Require
            // the signed count to agree across possible fixed render latencies.
            let mut low = f64::INFINITY;
            let mut high = f64::NEG_INFINITY;
            for lag in (0..=MAX_LAG_MS).step_by(4) {
                let delay = Duration::from_millis(lag);
                let counts = self.at(end - delay)? - self.at(start - delay)?;
                low = low.min(counts);
                high = high.max(counts);
            }
            let estimate = (low + high) / 2.;
            (estimate.abs() >= 5. && high - low <= estimate.abs() * 0.05)
                .then(|| estimate.round() as i64)
        }
    }

    #[derive(Default)]
    pub(super) struct Pairing {
        anchor: Option<Endpoint>,
        pan: Option<(Instant, Vec<u8>)>,
        long_pan: bool,
    }

    impl Pairing {
        fn pan_duration(&self) -> RangeInclusive<Duration> {
            if self.long_pan {
                Duration::from_millis(205)..=Duration::from_millis(285)
            } else {
                Duration::from_millis(105)..=Duration::from_millis(165)
            }
        }

        pub(super) fn pan_start(&self, end: Instant) -> Option<Instant> {
            let start = self.pan.as_ref()?.0;
            self.pan_duration()
                .contains(&end.saturating_duration_since(start))
                .then_some(start)
        }

        pub(super) fn frame(
            &mut self,
            frame: Vec<u8>,
            before: Motion,
            after: Motion,
            read: Range<Instant>,
            presented: Option<(Instant, Option<i64>)>,
            on_pair: &mut impl FnMut(&[u8], &[u8], i64, Duration, bool) -> bool,
        ) -> bool {
            let (begin, end) = (read.start, read.end);
            if before.epoch != after.epoch || end.duration_since(begin) > Duration::from_millis(90)
            {
                self.pan = None;
                return false;
            }
            if before != after || !before.settled(begin) {
                let Some((time, counts)) = presented else {
                    return false;
                };
                if time < after.settle_until || time < begin || time > end {
                    self.pan = None;
                    return false;
                }
                // A short stroke bracketed by quiet frames independently
                // confirms the gain even when the game's render rate is low.
                if after.last.duration_since(after.first) <= Duration::from_millis(350)
                    && self
                        .anchor
                        .as_ref()
                        .is_some_and(|a| a.immediately_precedes(after))
                {
                    self.pan = Some((time, frame));
                    return false;
                }
                if self.pan.as_ref().is_some_and(|(start, _)| {
                    time.saturating_duration_since(*start) < *self.pan_duration().start()
                }) {
                    return false;
                }
                let finished = self.pan.take().is_some_and(|(start, previous)| {
                    // Alternate durations so varying render delay cannot appear
                    // as the same gain merely from repeatedly using one baseline.
                    self.long_pan = !self.long_pan;
                    counts.is_some_and(|x| {
                        // Don't later emit the enclosing settled stroke as a second observation.
                        self.anchor = None;
                        on_pair(&previous, &frame, x, time.duration_since(start), true)
                    })
                });
                self.pan = Some((time, frame));
                return finished;
            }
            self.pan = None;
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
                previous.immediately_precedes(m)
                    && end.duration_since(m.last) <= Duration::from_millis(250)
                    && !duration.is_zero()
                    && duration <= Duration::from_millis(1400)
                    && m.x.unsigned_abs() >= 3
                    && m.x.unsigned_abs() * 5 >= m.travel_x * 4
                    && m.travel_y <= 2.max(m.travel_x / 5)
                    && on_pair(&previous.frame, &current.frame, m.x, duration, false)
            });
            self.anchor = Some(current);
            finished
        }
    }
}

#[cfg(windows)]
mod win {
    use super::pairing::{History, Motion, Pairing, QUIET};
    use super::*;
    use std::ptr::null_mut;
    use std::sync::atomic::Ordering;
    use std::sync::{Condvar, Mutex};
    use std::time::Instant;
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::*,
        System::{
            SystemInformation::GetTickCount64,
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
            },
            WindowsAndMessaging::{
                GetClientRect, GetForegroundWindow, GetMessageTime, GetWindowThreadProcessId,
                IsIconic,
            },
        },
    };

    const WIDTH: i32 = 320;
    const HEIGHT: i32 = 180;
    const BUTTON_SETTLE: Duration = Duration::from_millis(550);
    static LISTENING: AtomicBool = AtomicBool::new(false);
    static TRACK: Mutex<Option<Track>> = Mutex::new(None);
    static TRACK_RELEASED: Condvar = Condvar::new();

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
        background: bool,
        handle: Option<usize>,
        window: usize,
        held: u16,
        motion: Motion,
        history: History,
        seen_mouse: bool,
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
        fn invalidate(&mut self, now: Instant, cooldown: Duration) {
            self.history.clear();
            self.motion.invalidate(now, cooldown);
        }

        fn report(&mut self, now: Instant, foreground: usize, report: Report<'_>) {
            let selected = report.key == Some(self.device.as_str())
                && report.relative
                && self.handle.is_none_or(|h| h == report.handle);
            self.seen_mouse |= selected && (report.dx != 0 || report.dy != 0);
            if self.window == 0 {
                return;
            }
            let cooldown = if report.flags == 0 {
                QUIET
            } else {
                BUTTON_SETTLE
            };
            if foreground != self.window || !selected {
                self.invalidate(now, cooldown);
                return;
            }
            if report.flags != 0 {
                // Raw input encodes five down/up pairs in bits 0..9.
                let downs = report.flags & 0x155;
                let ups = (report.flags >> 1) & 0x155;
                self.held = (self.held | downs) & !ups;
                self.invalidate(now, cooldown);
            } else if self.held == 0 {
                // The device profile is keyed by VID:PID. Pin the first matching
                // moving handle so a second identical mouse cannot supply turns.
                self.handle = Some(report.handle);
                self.motion.movement(now, report.dx, report.dy);
                self.history.record(self.motion);
            }
        }
    }

    pub(crate) fn listening() -> bool {
        LISTENING.load(Ordering::Acquire)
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
        let front = if t.window == 0 {
            0
        } else {
            (unsafe { GetForegroundWindow() }) as usize
        };
        let now = Instant::now();
        t.report(
            now,
            front,
            Report {
                handle,
                key,
                relative,
                dx,
                dy,
                flags,
            },
        );
        // WM_INPUT has a coarse millisecond queue timestamp. Keep the QPC
        // delivery time for sub-tick precision, but discard backlogged motion.
        // Wrapping subtraction also works when the 32-bit message clock rolls.
        if t.window != 0
            && unsafe { (GetTickCount64() as u32).wrapping_sub(GetMessageTime() as u32) } > 24
        {
            t.invalidate(now, QUIET);
        }
    }

    pub(crate) fn removed_mouse(handle: usize) {
        if let Ok(mut lock) = TRACK.lock() {
            if let Some(t) = lock.as_mut().filter(|t| t.handle == Some(handle)) {
                t.held = 0;
                t.handle = None;
                t.invalidate(Instant::now(), QUIET);
            }
        }
    }

    // Own a shared reference to the existing RAWINPUT registration until after the gate closes.
    struct Session {
        _monitor: crate::active_mouse::Monitor,
    }

    impl Session {
        fn start(device: &str, background: bool, cancelled: &AtomicBool) -> Result<Self, String> {
            // Raw Input reports VID:PID, not the logical receiver family suffix.
            let device = device.split_once('#').map_or(device, |(base,_)| base);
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
            // Starting manual learning cancels the foreground worker. Let its
            // in-flight frame finish and hand over the raw listener.
            if !background && lock.as_ref().is_some_and(|t| t.background) {
                lock = TRACK_RELEASED
                    .wait_timeout_while(lock, Duration::from_secs(2), |t| {
                        t.as_ref().is_some_and(|t| t.background)
                    })
                    .map_err(|_| "Raw mouse listener unavailable.")?.0;
            }
            if cancelled.load(Ordering::Acquire) {
                return Err("Measurement cancelled.".into());
            }
            if lock.is_some() {
                return Err("Another measurement is active.".into());
            }
            *lock = Some(Track {
                device: device.to_ascii_lowercase(),
                background,
                handle: None,
                window: 0,
                held: 0,
                motion: Motion::new(Instant::now()),
                history: History::default(),
                seen_mouse: false,
            });
            LISTENING.store(true, Ordering::Release);
            Ok(Self { _monitor: monitor })
        }

        fn reset(&self, window: usize) {
            let mut lock = TRACK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let t = lock.as_mut().expect("live measurement");
            t.window = window;
            t.held = 0;
            t.invalidate(Instant::now(), QUIET);
        }

        fn seen_mouse(&self) -> bool {
            TRACK
                .lock()
                .is_ok_and(|lock| lock.as_ref().is_some_and(|t| t.seen_mouse))
        }

        fn pan_counts(&self, pair: &Pairing, end: Instant, motion: Motion) -> Option<i64> {
            let start = pair.pan_start(end)?;
            let lock = TRACK.lock().ok()?;
            let t = lock.as_ref()?;
            (motion.same_epoch(t.motion))
                .then(|| t.history.counts(start, end))
                .flatten()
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
                t.invalidate(Instant::now(), BUTTON_SETTLE);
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
            LISTENING.store(false, Ordering::Release);
            *lock = None;
            TRACK_RELEASED.notify_all();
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
        if let Some((dir, exe)) = expected.rsplit_once(r"\**\") {
            return crate::game_watcher::matches_launcher_scope(&process, dir, exe);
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
        Ready(Vec<u8>, Option<Instant>),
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
                    .map_or(Read::Pending, |pixels| Read::Ready(pixels, None))),
                Self::Wgc {
                    capture,
                    missing_since,
                } => {
                    match capture.read(size, begin) {
                        Ok(Some((frame, presented))) => {
                            *missing_since = None;
                            return Ok(Read::Ready(frame, Some(presented)));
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
                    background: false,
                    handle: None,
                    window: 11,
                    held: 0,
                    motion: Motion::new(t),
                    history: History::default(),
                    seen_mouse: false,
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
                let mut reject =
                    |_: &[u8], _: &[u8], _, _, _| panic!("paired across {disturbance}");
                pairing.frame(
                    vec![0],
                    track.motion,
                    track.motion,
                    elapsed(120)..elapsed(122),
                    None,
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
                    elapsed(310)..elapsed(312),
                    None,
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
        fn launcher_scopes_accept_nested_games_but_never_an_unrelated_drive_or_helper() {
            let game = r"C:\Games\Install\bin\Shooter.EXE";
            let scope = "c:/games/install/**/*";
            assert!(matches_path(game, scope));
            assert!(!matches_path(r"C:\Games\Install2\bin\Shooter.exe", scope));
            assert!(!matches_path(r"C:\Games\Install\launcher.exe", scope));
            assert!(!matches_path(r"C:\Games\Install\bin\CrashReportClient.exe", scope));
            assert!(!matches_path(game, "c:/**/*"));
            assert!(matches_path(game, "c:/**/shooter.exe"));
            assert!(!matches_path(game, "d:/**/shooter.exe"));
            assert!(!matches_path(game, "c:/**/other.exe"));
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

    /// Completes normally on a completed pair or expiry of the observation
    /// budget. The estimator can explain expiry from the final status counters.
    pub fn observe(
        exes: &[String],
        device: &str,
        foreground_pid: Option<u32>,
        cancelled: &AtomicBool,
        mut on_status: impl FnMut(CaptureStatus),
        mut on_pair: impl FnMut(&[u8], &[u8], i64, Duration, bool) -> bool,
    ) -> Result<(), String> {
        if exes.iter().all(|s| s.trim().is_empty()) {
            return Err("This game has no executable to observe.".into());
        }
        let _dpi_context = CaptureDpiContext::enter();
        let session = Session::start(device, foreground_pid.is_some(), cancelled)?;
        let mut last_poll = Instant::now();
        let deadline = last_poll + Duration::from_secs(15 * 60);
        let mut in_game = Duration::ZERO;
        let mut last_status = None;
        let mut last_update = last_poll;
        let mut status = CaptureStatus::default();
        let mut owner = (0, 0);
        let mut matched = false;
        let mut context = None;
        let mut frames = None;
        let mut pair = Pairing::default();
        loop {
            let now = Instant::now();
            if status.window {
                in_game += now.duration_since(last_poll);
            }
            last_poll = now;
            status.mouse = session.seen_mouse();
            if cancelled.load(Ordering::Acquire) {
                on_status(status);
                return Err("Measurement cancelled.".into());
            }
            if in_game >= Duration::from_secs(180) || now >= deadline {
                on_status(status);
                return Ok(());
            }
            let front = foreground();
            if front != owner {
                owner = front;
                matched = front.0 != 0 && front.1 != 0 && matches_process(front.1, exes);
            }
            if foreground_pid.is_some_and(|pid| pid != front.1 || !matched) {
                return Err("The foreground game changed.".into());
            }
            status.window = matched;
            let flags = (status.window, status.mouse);
            if last_status != Some(flags)
                || now.duration_since(last_update) >= Duration::from_millis(500)
            {
                on_status(status);
                last_status = Some(flags);
                last_update = now;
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
                if let Some(before) = session.snapshot() {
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
                            Some(Read::Ready(frame, presented)) => {
                                status.frames = status.frames.saturating_add(1);
                                if let Some(after) = session.snapshot() {
                                    let pan = presented
                                        .map(|time| (time, session.pan_counts(&pair, time, after)));
                                    if !cancelled.load(Ordering::Acquire)
                                        && pair.frame(
                                            frame,
                                            before,
                                            after,
                                            begin..Instant::now(),
                                            pan,
                                            &mut |a, b, x, duration, is_pan| {
                                                status.pairs = status.pairs.saturating_add(1);
                                                on_pair(a, b, x, duration, is_pan)
                                            },
                                        )
                                    {
                                        status.mouse = session.seen_mouse();
                                        on_status(status);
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
    }
}

#[cfg(test)]
mod tests {
    use super::pairing::{History, Motion, Pairing, QUIET};
    use std::time::{Duration, Instant};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn pairs_smooth_pans_with_delayed_frames_without_idle_endpoints() {
        let t = Instant::now();
        let mut motion = Motion::new(t);
        let mut pairing = Pairing::default();
        let mut history = History::default();
        let mut previous_end = 0;
        let mut speeds = Vec::new();
        let mut lengths = Vec::new();
        let mut accumulated = vec![0_i32];
        let mut before = motion;
        // A 100 Hz game sampled every fourth frame. Input arrives at 500 Hz,
        // and the render latency varies by 4 ms. No sampled frame is at rest.
        for time in 1..=3600 {
            let speed = if time <= 1160 {
                2
            } else if time <= 2320 {
                4
            } else {
                -3
            };
            let dx = if time % 2 == 0 {
                speed
                    + if time % 10 == 0 {
                        1
                    } else if time % 10 == 2 {
                        -1
                    } else {
                        0
                    }
            } else {
                0
            };
            accumulated.push(accumulated.last().unwrap() + dx);
            if dx != 0 {
                motion.movement(t + ms(time), dx, i32::from(time % 94 == 0));
                history.record(motion);
            }
            if time % 40 == 30 {
                before = motion;
            }
            if time % 40 == 0 {
                let presented = time - 5;
                let mut frame = presented.to_le_bytes().to_vec();
                let lag = 28 + (time / 40) % 5;
                frame.extend(accumulated[(presented - lag) as usize].to_le_bytes());
                let stamp = t + ms(presented);
                let counts = pairing
                    .pan_start(stamp)
                    .and_then(|start| history.counts(start, stamp));
                pairing.frame(
                    frame,
                    before,
                    motion,
                    t + ms(time - 10)..t + ms(time),
                    Some((stamp, counts)),
                    &mut |a, b, dx, _, is_pan| {
                        assert!(is_pan);
                        let instant = |f: &[u8]| u64::from_le_bytes(f[..8].try_into().unwrap());
                        let angle = |f: &[u8]| i32::from_le_bytes(f[8..].try_into().unwrap());
                        assert!(instant(a) >= previous_end, "overlapping samples");
                        previous_end = instant(b);
                        let counts_seen_by_game = f64::from(angle(b) - angle(a));
                        assert!(
                            (counts_seen_by_game / dx as f64 - 1.).abs() <= 0.05,
                            "biased counts {dx} for {counts_seen_by_game} across {}..{}",
                            instant(a),
                            instant(b)
                        );
                        speeds.push(dx as f64 / (instant(b) - instant(a)) as f64);
                        lengths.push(instant(b) - instant(a));
                        false
                    },
                );
            }
        }
        for speed in [1., 2., -1.5] {
            assert!(
                speeds.iter().any(|s| (s - speed).abs() < 0.1),
                "missing pan speed {speed}, got {speeds:?}"
            );
        }
        assert!(
            lengths
                .iter()
                .filter(|&&n| (105..=165).contains(&n))
                .count()
                >= 2
        );
        assert!(
            lengths
                .iter()
                .filter(|&&n| (205..=285).contains(&n))
                .count()
                >= 2
        );
    }

    #[test]
    fn short_pan_bracketed_by_idle_frames_produces_one_settled_confirmation() {
        let t = Instant::now();
        let mut m = Motion::new(t);
        let mut history = History::default();
        let mut pair = Pairing::default();
        let mut samples = Vec::new();
        for time in 0..=600 {
            if (160..=430).contains(&time) {
                m.movement(t + ms(time), 1, 0);
                history.record(m);
            }
            // A fresh idle frame, a 120 ms frame gap, then regular frames, with
            // valid timed pan endpoints inside the 270 ms mouse stroke.
            if [140, 260, 300, 340, 380, 420, 460, 500, 550, 590].contains(&time) {
                let stamp = t + ms(time);
                let counts = pair
                    .pan_start(stamp)
                    .and_then(|start| history.counts(start, stamp));
                pair.frame(
                    vec![],
                    m,
                    m,
                    stamp..stamp + ms(1),
                    Some((stamp, counts)),
                    &mut |_, _, dx, duration, is_pan| {
                        samples.push((dx, duration, is_pan));
                        false
                    },
                );
            }
        }
        assert_eq!(samples, [(271, ms(270), false)]);
    }

    #[test]
    fn moving_pairs_reject_changes_in_speed_direction_pitch_and_input_gaps() {
        let t = Instant::now();
        for disturbance in ["speed", "direction", "pitch", "stall", "device change"] {
            let mut history = History::default();
            let mut m = Motion::new(t);
            for time in 0..=280 {
                let disturbed = (145..=190).contains(&time);
                if disturbed && disturbance == "stall" {
                    continue;
                }
                if time == 160 && disturbance == "device change" {
                    history.clear();
                    m.invalidate(t + ms(time), QUIET);
                }
                let (dx, dy) = match (disturbed, disturbance) {
                    (true, "speed") => (5, 0),
                    (true, "direction") => (-2, 0),
                    (true, "pitch") => (2, 5),
                    _ => (2, 0),
                };
                m.movement(t + ms(time), dx, dy);
                history.record(m);
            }
            assert_eq!(
                history.counts(t + ms(125), t + ms(270)),
                None,
                "accepted {disturbance}"
            );
        }
    }

    #[test]
    fn emits_signed_counts_and_actual_motion_time_once_per_settled_turn() {
        let t = Instant::now();
        let mut motion = Motion::new(t);
        let mut pair = Pairing::default();
        let mut actual = Vec::new();
        let mut callback = |a: &[u8], b: &[u8], x, duration, is_pan: bool| {
            assert!(!is_pan);
            actual.push((a[0], b[0], x, duration));
            false
        };
        pair.frame(
            vec![10],
            motion,
            motion,
            t + ms(115)..t + ms(118),
            None,
            &mut callback,
        );
        motion.movement(t + ms(148), -25, 0);
        motion.movement(t + ms(170), -40, 1);
        // No endpoint before the game had time to render the last input.
        pair.frame(
            vec![11],
            motion,
            motion,
            t + ms(220)..t + ms(224),
            None,
            &mut callback,
        );
        pair.frame(
            vec![12],
            motion,
            motion,
            t + ms(289)..t + ms(292),
            None,
            &mut callback,
        );
        pair.frame(
            vec![13],
            motion,
            motion,
            t + ms(310)..t + ms(312),
            None,
            &mut callback,
        );
        motion.movement(t + ms(349), 35, -1);
        motion.movement(t + ms(379), 34, 1);
        pair.frame(
            vec![14],
            motion,
            motion,
            t + ms(493)..t + ms(495),
            None,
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
            let mut reject = |_: &[u8], _: &[u8], _, _, _| panic!("accepted {reason}");
            pair.frame(
                vec![0],
                motion,
                motion,
                t + ms(120)..t + ms(123),
                None,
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
                t + ms(end)..t + ms(end + 4),
                None,
                &mut reject,
            );
        }
    }
}
