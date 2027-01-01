//! Sound output on Windows and macOS.
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub const RATE: u32 = 48000;
/// Bytes per second (stereo, 16 bit)
pub const BYTES: usize = RATE as usize * 4;
/// 100 ms, so volume and pause take effect immediately
const ROOM: usize = RATE as usize / 10 * 2;

#[derive(Default)]
struct Queue {
    samples: VecDeque<i16>,
    /// Seconds the system still needs after taking the samples
    system: f64,
    broken: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

pub struct Output {
    shared: Shared,
    _stream: cpal::Stream,
}

impl Output {
    pub fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: RATE,
            buffer_size: cpal::BufferSize::Default,
        };
        let shared = Shared::default();
        let (ours, errors) = (Arc::clone(&shared), Arc::clone(&shared));
        let stream = device
            .build_output_stream(
                config,
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let time = info.timestamp();
                    let mut q = ours.0.lock().unwrap();
                    q.system = time.playback.duration_since(time.callback).as_secs_f64();
                    for o in out {
                        *o = f32::from(q.samples.pop_front().unwrap_or(0)) / 32768.0;
                    }
                    ours.1.notify_all();
                },
                move |e| {
                    use cpal::ErrorKind::{DeviceNotAvailable, StreamInvalidated};
                    if matches!(e.kind(), DeviceNotAvailable | StreamInvalidated) {
                        errors.0.lock().unwrap().broken = true;
                        errors.1.notify_all();
                    }
                },
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(Self {
            shared,
            _stream: stream,
        })
    }

    /// Waits until the buffer has room. false = sound output has failed
    pub fn write(&mut self, data: &[u8]) -> bool {
        let q = self.shared.0.lock().unwrap();
        let full = |q: &mut Queue| !q.broken && q.samples.len() >= ROOM;
        let second = Duration::from_secs(1);
        let (mut q, wait) = self.shared.1.wait_timeout_while(q, second, full).unwrap();
        if q.broken || wait.timed_out() {
            return false;
        }
        let samples = data.chunks_exact(2);
        q.samples
            .extend(samples.map(|b| i16::from_le_bytes([b[0], b[1]])));
        true
    }

    /// Seconds until the most recently written data is heard
    pub fn latency(&mut self) -> f64 {
        let q = self.shared.0.lock().unwrap();
        q.samples.len() as f64 / f64::from(RATE * 2) + q.system.min(1.0)
    }
}
