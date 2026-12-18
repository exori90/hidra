//! What the music and screen lighting follow: how loud the computer plays, and the colours
//! on the screen. Each is only listened to or looked at while a device shows it, on a
//! thread of its own, and every device reads the same, so they go together.
//!
//! Only on Windows so far. Elsewhere the lights of these effects stay dark, and the
//! settings window doesn't offer them.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use hidra_core::lighting::{Effect, Live};

static LIVE: Mutex<Live> = Mutex::new(Live { level: 0.0, screen: Vec::new() });

/// How many devices want each, and whether its thread runs.
struct Source {
    wanted: AtomicUsize,
    running: AtomicBool,
    run: fn(&dyn Fn() -> bool),
    name: &'static str,
}

static MUSIC: Source = Source { wanted: AtomicUsize::new(0), running: AtomicBool::new(false), run: imp::music, name: "music" };
static SCREEN: Source = Source { wanted: AtomicUsize::new(0), running: AtomicBool::new(false), run: imp::screen, name: "screen" };

/// Keeps a source going while it lives.
pub struct Wanted(&'static Source);

impl Drop for Wanted {
    fn drop(&mut self) {
        self.0.wanted.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Start following what this effect follows, if it follows anything.
pub fn want(effect: Effect) -> Option<Wanted> {
    let source = match effect {
        Effect::Music => &MUSIC,
        Effect::Screen => &SCREEN,
        _ => return None,
    };
    source.wanted.fetch_add(1, Ordering::SeqCst);
    start(source);
    Some(Wanted(source))
}

fn start(source: &'static Source) {
    if source.running.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name(source.name.into()).spawn(move || loop {
        tracing::info!("following the {}", source.name);
        (source.run)(&|| source.wanted.load(Ordering::SeqCst) > 0);
        tracing::info!("no longer following the {}", source.name);
        source.running.store(false, Ordering::SeqCst);
        // Someone may have wanted it again just now.
        if source.wanted.load(Ordering::SeqCst) == 0 || source.running.swap(true, Ordering::SeqCst) {
            return;
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("cannot follow the {}: {e}", source.name);
        source.running.store(false, Ordering::SeqCst);
    }
}

/// What the effects show now.
pub fn now() -> Live {
    LIVE.lock().unwrap().clone()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn set(change: impl FnOnce(&mut Live)) {
    change(&mut LIVE.lock().unwrap());
}

/// Turns loudness into a level that uses the whole range, for quiet and loud music alike.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Default)]
struct Meter {
    level: f32,
    /// The loudest lately, slowly forgotten.
    peak: f32,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Meter {
    /// One block of sound, `seconds` long, with this root mean square.
    fn feed(&mut self, rms: f32, seconds: f32) -> f32 {
        // The peak halves in about ten seconds; the level falls quickly but not at once.
        self.peak = rms.max(self.peak * 0.5f32.powf(seconds / 10.0)).max(0.01);
        let now = (rms / self.peak).clamp(0.0, 1.0);
        self.level = if now > self.level { now } else { (self.level * 0.02f32.powf(seconds)).max(now) };
        self.level
    }

    /// Nothing came for this long: no sound plays.
    fn silence(&mut self, seconds: f32) -> f32 {
        self.feed(0.0, seconds)
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn rms(samples: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = samples.fold((0.0f32, 0u32), |(s, n), v| (s + v * v, n + 1));
    if n == 0 {
        0.0
    } else {
        (sum / n as f32).sqrt()
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::{rms, set, Meter};

    /// Listens to what the speakers or headphones play ("loopback"), and asks again when
    /// that ends, since another device may be in use by then.
    pub fn music(on: &dyn Fn() -> bool) {
        while on() {
            if let Err(e) = listen(on) {
                tracing::warn!("music: {e}");
                set(|l| l.level = 0.0);
                for _ in 0..50 {
                    if !on() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        set(|l| l.level = 0.0);
    }

    pub(super) fn listen(on: &dyn Fn() -> bool) -> Result<(), String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("nothing plays sound")?;
        let id = device.id().ok();
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate() as f32 * f32::from(config.channels());
        let meter = Arc::new(Mutex::new((Meter::default(), Instant::now())));
        let m = Arc::clone(&meter);
        let heard = move |samples: &mut dyn Iterator<Item = f32>, n: usize| {
            let level = rms(samples);
            let mut m = m.lock().unwrap();
            let level = m.0.feed(level, n as f32 / rate);
            m.1 = Instant::now();
            set(|l| l.level = level);
        };
        let err = |e| tracing::warn!("music: {e}");
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(config.into(), move |d: &[f32], _: &_| heard(&mut d.iter().copied(), d.len()), err, None),
            cpal::SampleFormat::I16 => device.build_input_stream(config.into(), move |d: &[i16], _: &_| heard(&mut d.iter().map(|v| f32::from(*v) / 32768.0), d.len()), err, None),
            f => return Err(format!("sound as {f} isn't understood")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        let mut checked = Instant::now();
        while on() {
            std::thread::sleep(Duration::from_millis(50));
            // Windows sends nothing while nothing plays.
            let mut m = meter.lock().unwrap();
            let quiet = m.1.elapsed().as_secs_f32();
            if quiet > 0.1 {
                let level = m.0.silence(0.05);
                set(|l| l.level = level);
            }
            drop(m);
            if checked.elapsed() > Duration::from_secs(3) {
                checked = Instant::now();
                if host.default_output_device().and_then(|d| d.id().ok()) != id {
                    tracing::info!("music: the sound goes elsewhere now");
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Columns and rows the screen is shrunk to.
    const COLUMNS: i32 = 32;
    const ROWS: i32 = 8;

    /// Shrinks the main screen to a few pixels ten times a second.
    pub fn screen(on: &dyn Fn() -> bool) {
        use windows_sys::Win32::Graphics::Gdi::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        // SAFETY: the handles are made, used and freed here, and the buffer is as large as
        // the bitmap that is copied into it.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let small = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, COLUMNS, ROWS);
            let old = SelectObject(small, bitmap as _);
            SetStretchBltMode(small, HALFTONE);
            SetBrushOrgEx(small, 0, 0, std::ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = COLUMNS;
            info.bmiHeader.biHeight = -ROWS;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = vec![0u8; (COLUMNS * ROWS * 4) as usize];
            while on() {
                let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                let copied =
                    StretchBlt(small, 0, 0, COLUMNS, ROWS, screen, 0, 0, w, h, SRCCOPY) != 0 && GetDIBits(small, bitmap, 0, ROWS as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) == ROWS;
                if copied {
                    let columns = super::columns(&pixels, COLUMNS as usize, ROWS as usize);
                    set(|l| l.screen = columns);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            SelectObject(small, old);
            DeleteObject(bitmap as _);
            DeleteDC(small);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        set(|l| l.screen.clear());
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn music(_: &dyn Fn() -> bool) {}
    pub fn screen(_: &dyn Fn() -> bool) {}
}

/// The colour of each column of a small picture, as blue, green, red and a spare byte
/// per pixel, row by row. A bit more vivid than the average, since mixing greys it.
#[cfg_attr(not(windows), allow(dead_code))]
fn columns(pixels: &[u8], columns: usize, rows: usize) -> Vec<[u8; 3]> {
    (0..columns)
        .map(|x| {
            let sum = (0..rows).fold([0u32; 3], |s, y| {
                let p = &pixels[(y * columns + x) * 4..][..3];
                [s[0] + u32::from(p[2]), s[1] + u32::from(p[1]), s[2] + u32::from(p[0])]
            });
            vivid(sum.map(|v| (v / rows as u32) as u8))
        })
        .collect()
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Further from grey by half.
fn vivid(c: [u8; 3]) -> [u8; 3] {
    let grey = (u16::from(c[0]) + u16::from(c[1]) + u16::from(c[2])) as f32 / 3.0;
    c.map(|v| (grey + (f32::from(v) - grey) * 1.5).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_and_quiet_music_both_light_up() {
        let mut m = Meter::default();
        assert!(m.feed(0.05, 0.01) > 0.99, "quiet music is the loudest so far");
        assert!(m.feed(0.025, 0.01) > 0.45);
        // Silence fades out within a second.
        for _ in 0..20 {
            m.silence(0.05);
        }
        assert!(m.level < 0.05);
        assert!(m.feed(0.5, 0.01) > 0.99);
        assert_eq!(rms([0.5, -0.5].into_iter()), 0.5);
        assert_eq!(rms(std::iter::empty()), 0.0);
    }

    #[test]
    fn columns_of_the_screen() {
        // Two columns, two rows: red on the left, blue on the right.
        let pixels = [0, 0, 200, 0, 200, 0, 0, 0, 0, 0, 100, 0, 100, 0, 0, 0];
        assert_eq!(columns(&pixels, 2, 2), vec![[200, 0, 0], [0, 0, 200]]);
        assert_eq!(vivid([100, 100, 100]), [100, 100, 100]);
        assert_eq!(vivid([120, 100, 80]), [130, 100, 70]);
    }

    /// Listens to the computer for two seconds and looks at its screen.
    #[test]
    #[ignore = "listens to what this computer plays"]
    fn the_real_sound_and_screen() {
        let (music, screen) = (want(Effect::Music).unwrap(), want(Effect::Screen).unwrap());
        let mut loudest = 0.0f32;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            loudest = loudest.max(now().level);
        }
        println!("loudest {loudest}, screen {:?}", now().screen.first());
        #[cfg(windows)]
        {
            let t = std::time::Instant::now();
            println!("listening: {:?}", imp::listen(&|| t.elapsed().as_secs() < 1));
        }
        assert_eq!(now().screen.len(), 32);
        drop((music, screen));
    }

    #[test]
    fn followed_while_wanted() {
        assert!(want(Effect::Rainbow).is_none());
        let a = want(Effect::Screen).unwrap();
        let b = want(Effect::Screen).unwrap();
        drop(a);
        assert_eq!(SCREEN.wanted.load(Ordering::SeqCst), 1);
        drop(b);
        assert_eq!(SCREEN.wanted.load(Ordering::SeqCst), 0);
        for _ in 0..100 {
            if !SCREEN.running.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("still looking at the screen");
    }
}
