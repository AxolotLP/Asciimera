//! Tonausgabe über PulseAudio/PipeWire. Die Bibliothek wird erst zur Laufzeit geladen,
//! fehlt sie, läuft die App ohne Ton.
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null;

use libloading::Library;

pub const RATE: u32 = 48000;
/// Bytes pro Sekunde (Stereo, 16 Bit)
pub const BYTES: usize = RATE as usize * 4;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type New = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const SampleSpec,
    *const c_void,
    *const BufferAttr,
    *mut c_int,
) -> *mut c_void;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type Latency = unsafe extern "C" fn(*mut c_void, *mut c_int) -> u64;
type Free = unsafe extern "C" fn(*mut c_void);

pub struct Output {
    handle: *mut c_void,
    write: Write,
    latency: Latency,
    free: Free,
    _lib: Library,
}

impl Output {
    pub fn open() -> Option<Self> {
        const PLAYBACK: c_int = 1;
        const S16LE: c_int = 3;
        let spec = SampleSpec {
            format: S16LE,
            rate: RATE,
            channels: 2,
        };
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: BYTES as u32 / 10, // 100 ms, damit Lautstärke und Pause sofort wirken
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: u32::MAX,
        };
        // SAFETY: Signaturen und Strukturen entsprechen pulse/simple.h, die Bibliothek
        // bleibt so lange geladen wie die Funktionszeiger benutzt werden.
        unsafe {
            let lib = Library::new("libpulse-simple.so.0").ok()?;
            let new = *lib.get::<New>(b"pa_simple_new\0").ok()?;
            let write = *lib.get::<Write>(b"pa_simple_write\0").ok()?;
            let latency = *lib.get::<Latency>(b"pa_simple_get_latency\0").ok()?;
            let free = *lib.get::<Free>(b"pa_simple_free\0").ok()?;
            let handle = new(
                null(),
                c"Asciimera".as_ptr(),
                PLAYBACK,
                null(),
                c"Vorschau".as_ptr(),
                &spec,
                null(),
                &attr,
                std::ptr::null_mut(),
            );
            // Erst prüfen, dann bauen: Drop darf nie einen leeren Zeiger freigeben
            if handle.is_null() {
                return None;
            }
            Some(Self {
                handle,
                write,
                latency,
                free,
                _lib: lib,
            })
        }
    }

    /// Wartet, bis im Puffer Platz ist. false = Tonausgabe ist ausgefallen
    pub fn write(&mut self, data: &[u8]) -> bool {
        // SAFETY: handle ist gültig, Zeiger und Länge gehören zusammen
        unsafe {
            (self.write)(
                self.handle,
                data.as_ptr().cast(),
                data.len(),
                std::ptr::null_mut(),
            ) >= 0
        }
    }

    /// Sekunden, bis zuletzt geschriebene Daten zu hören sind
    pub fn latency(&mut self) -> f64 {
        // SAFETY: handle ist gültig
        let us = unsafe { (self.latency)(self.handle, std::ptr::null_mut()) };
        if us > 5_000_000 { 0.0 } else { us as f64 / 1e6 }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: handle wird genau einmal freigegeben
        unsafe { (self.free)(self.handle) }
    }
}
