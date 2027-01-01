//! Plays the ASCII video, the picture follows the sound.
use std::collections::VecDeque;
use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::audio::{self, Output};
use crate::convert::{Rgb, Settings};
use crate::media::{Frames, Media};
use crate::system::{self, ffmpeg};

const BUFFER: usize = 10;
/// The picture starts without the sound if that takes longer
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    frames: VecDeque<(f64, Option<Rgb>)>,
    eof: bool,
    error: Option<String>,
    stopped: bool,
    /// Clock is running (buffer has been filled and has not run dry)
    running: bool,
    /// Time the clock was last set to
    time: f64,
    set_at: Option<Instant>,
    /// Sound sets the clock
    sound: bool,
    /// The first sound can be played at once
    sound_ready: bool,
}

impl State {
    fn now(&self) -> f64 {
        match self.set_at {
            Some(at) if self.running => self.time + at.elapsed().as_secs_f64(),
            _ => self.time,
        }
    }

    fn set(&mut self, t: f64) {
        self.time = t;
        self.set_at = Some(Instant::now());
    }
}

struct Shared {
    state: Mutex<State>,
    cond: Condvar,
    stop: AtomicBool,
}

pub enum Tick {
    /// Nothing new
    Wait,
    /// New frame and its time in the video
    Frame(Rgb, f64),
    /// Finished, possibly with an error
    End(Option<String>),
}

pub struct Player {
    shared: Arc<Shared>,
    start: f64,
    created: Instant,
    fps: f64,
    shown: f64,
    now: f64,
}

/// Volume 0..=100, shared by all runs
pub type Volume = Arc<AtomicU32>;

impl Player {
    pub fn new(
        media: &Media,
        s: &Settings,
        start: f64,
        original: Option<(usize, usize)>,
        volume: Volume,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                sound: media.has_audio,
                ..Default::default()
            }),
            cond: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let (sh, m, s) = (shared.clone(), media.clone(), s.clone());
        std::thread::spawn(move || {
            let result = video(&sh, &m, &s, start, original);
            let mut st = sh.state.lock().unwrap();
            st.eof = true;
            st.error = result.err();
            sh.cond.notify_all();
        });
        if media.has_audio {
            let (sh, m) = (shared.clone(), media.clone());
            std::thread::spawn(move || {
                sound(&sh, &m, start, &volume);
                let mut st = sh.state.lock().unwrap();
                // The clock continues seamlessly without sound
                let now = st.now();
                st.sound = false;
                st.set(now);
            });
        }
        Self {
            shared,
            start,
            created: Instant::now(),
            fps: media.fps,
            shown: 0.0,
            now: 0.0,
        }
    }

    pub fn tick(&mut self) -> Tick {
        let mut st = self.shared.state.lock().unwrap();
        if !st.running {
            if !st.eof && st.frames.len() < BUFFER {
                return Tick::Wait;
            }
            // Otherwise the picture would run ahead and then stand still until the sound has caught up
            if st.sound && !st.sound_ready && self.created.elapsed() < PATIENCE {
                return Tick::Wait;
            }
            st.running = true;
            let t = st.time;
            st.set(t);
            self.shared.cond.notify_all();
        }
        self.now = self.now.max(st.now());
        let mut show = None;
        while st.frames.front().is_some_and(|f| f.0 <= self.now) {
            if let Some((t, frame)) = st.frames.pop_front() {
                self.shown = t;
                show = frame.or(show);
            }
        }
        self.shared.cond.notify_all();
        if let Some(f) = show {
            return Tick::Frame(f, self.start + self.shown);
        }
        if st.frames.is_empty() {
            if st.eof {
                if st.error.is_some() || self.now > self.shown + 1.0 / self.fps {
                    return Tick::End(st.error.take());
                }
            } else if self.now > self.shown + 0.3 {
                // Conversion cannot keep up: stop and buffer
                st.running = false;
                st.time = self.shown;
                self.now = self.shown;
            }
        }
        Tick::Wait
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.state.lock().unwrap().stopped = true;
        self.shared.cond.notify_all();
    }
}

fn video(
    sh: &Shared,
    media: &Media,
    s: &Settings,
    start: f64,
    original: Option<(usize, usize)>,
) -> Result<(), String> {
    let mut frames =
        Frames::new(media, s, media.fps, start, original).map_err(|e| e.to_string())?;
    let mut skipped = 0;
    loop {
        if sh.stop.load(Relaxed) {
            return Ok(());
        }
        let late = |t: f64| {
            let behind = t < sh.state.lock().unwrap().now() - 0.05;
            skipped = if behind && skipped < 3 {
                skipped + 1
            } else {
                0
            };
            skipped > 0
        };
        let Some(item) = frames.next(late).map_err(|e| e.to_string())? else {
            return Ok(());
        };
        let st = sh.state.lock().unwrap();
        let mut st = sh
            .cond
            .wait_while(st, |st| !st.stopped && st.frames.len() >= BUFFER)
            .unwrap();
        st.frames.push_back(item);
    }
}

fn sound(sh: &Shared, media: &Media, start: f64, volume: &AtomicU32) {
    let Some(mut out) = Output::open() else {
        return;
    };
    let mut cmd = ffmpeg();
    cmd.args(["-nostdin", "-v", "quiet", "-ss", &format!("{start:.3}")]);
    let child = system::input(&mut cmd, &media.path)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "aresample=async=1:first_pts=0",
            "-ar",
            "48000",
        ])
        .args(["-ac", "2", "-f", "s16le", "-"])
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return;
    };
    let mut pipe = child.stdout.take().expect("output is piped");
    let mut buf = vec![0u8; audio::BYTES / 50]; // 20 ms
    let mut written = 0usize;
    while pipe.read_exact(&mut buf).is_ok() {
        let mut st = sh.state.lock().unwrap();
        st.sound_ready = true;
        let st = sh
            .cond
            .wait_while(st, |st| !st.stopped && !st.running)
            .unwrap();
        if st.stopped {
            break;
        }
        drop(st);
        // Squaring makes the slider sound more even
        let v = (volume.load(Relaxed) as f32 / 100.0).powi(2);
        for s in buf.chunks_exact_mut(2) {
            let x = f32::from(i16::from_le_bytes([s[0], s[1]])) * v;
            s.copy_from_slice(&(x as i16).to_le_bytes());
        }
        if !out.write(&buf) {
            break;
        }
        written += buf.len();
        let heard = written as f64 / audio::BYTES as f64 - out.latency();
        let mut st = sh.state.lock().unwrap();
        if st.running {
            st.set(heard); // below zero until the first sound is heard
        }
    }
    _ = child.kill();
    _ = child.wait();
    // Let the rest of the buffer play out
    if !sh.stop.load(Relaxed) {
        std::thread::sleep(Duration::from_secs_f64(out.latency().min(0.5)));
    }
}
