//! Bilder und Videos lesen und schreiben. Videos laufen über das FFmpeg-Programm.
use std::collections::VecDeque;
use std::io::{BufWriter, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use regex_lite::Regex;

use crate::convert::{self, Levels, Rgb, Settings};

pub const IMAGE_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "avif", "ico", "ppm", "tga",
];
pub const VIDEO_EXT: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg", "wmv", "flv", "ts", "mts", "m2ts",
    "3gp", "ogv", "gif",
];
pub const IMAGE_OUT: &[&str] = &["png", "jpg", "jpeg", "webp", "txt"];
pub const VIDEO_OUT: &[&str] = &["mp4", "gif"];

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Message(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("abgebrochen"),
            Self::Message(m) => f.write_str(m),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        Self::Message(match e.kind() {
            K::NotFound => "Datei oder Ordner nicht gefunden.".into(),
            K::PermissionDenied => "Kein Zugriff auf die Datei oder den Ordner.".into(),
            K::StorageFull => "Der Datenträger ist voll.".into(),
            _ => e.to_string(),
        })
    }
}

impl From<image::ImageError> for Error {
    fn from(e: image::ImageError) -> Self {
        match e {
            image::ImageError::IoError(e) => e.into(),
            e => Self::Message(e.to_string()),
        }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Message(m.into()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub path: PathBuf,
    pub is_video: bool,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: f64,
    pub has_audio: bool,
}

impl Media {
    /// Zeitpunkt des letzten sicher lesbaren Bildes
    pub fn last(&self) -> f64 {
        if self.is_video {
            (self.duration - 2.0 / self.fps - 0.05).max(0.0)
        } else {
            0.0
        }
    }
}

pub fn extension(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// FFmpeg neben dem Programm, sonst das des Systems
pub fn ffmpeg() -> Command {
    let exe = std::env::var_os("ASCII_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|e| Some(e.parent()?.join("ffmpeg")))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| "ffmpeg".into())
        });
    Command::new(exe)
}

fn spawn(cmd: &mut Command) -> Result<Child> {
    cmd.spawn()
        .map_err(|e| Error::Message(format!("FFmpeg lässt sich nicht starten: {e}")))
}

fn last_line(text: &str) -> String {
    let line = text.lines().rev().find(|l| !l.trim().is_empty());
    line.unwrap_or("unbekannter Fehler").trim().to_owned()
}

/// Liest Fehlermeldungen nebenher mit, damit FFmpeg nicht an einer vollen Pipe hängt
fn collect(mut err: ChildStderr) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        _ = err.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn flatten(im: &DynamicImage, light_bg: bool) -> Rgb {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let data = if im.color().has_alpha() {
        let bg = if light_bg { 255 } else { 0 };
        im.to_rgba8()
            .pixels()
            .flat_map(|p| {
                let a = u32::from(p[3]);
                [0, 1, 2].map(|i| ((u32::from(p[i]) * a + bg * (255 - a) + 127) / 255) as u8)
            })
            .collect()
    } else {
        im.to_rgb8().into_raw()
    };
    Rgb { w, h, data }
}

pub fn load_image(path: &Path, light_bg: bool) -> Result<Rgb> {
    let read = || -> Result<DynamicImage> {
        let mut reader = ImageReader::open(path)?.with_guessed_format()?;
        reader.no_limits();
        let mut decoder = reader.into_decoder()?;
        let turn = decoder.orientation()?;
        let mut im = DynamicImage::from_decoder(decoder)?;
        im.apply_orientation(turn);
        Ok(im)
    };
    std::fs::File::open(path)?;
    match read() {
        Ok(im) => Ok(flatten(&im, light_bg)),
        // Formate wie AVIF kennt FFmpeg
        Err(e) => video_frame(path, 0.0).map_err(|_| e),
    }
}

/// Einzelbild in Anzeigegröße (Drehung und Pixelseitenverhältnis beachtet)
pub fn video_frame(path: &Path, t: f64) -> Result<Rgb> {
    let out = ffmpeg()
        .args(["-nostdin", "-v", "error", "-ss", &format!("{t:.3}"), "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=iw*sar:ih,setsar=1",
        ])
        .args(["-f", "image2pipe", "-c:v", "ppm", "-"])
        .output()
        .map_err(|e| Error::Message(format!("FFmpeg lässt sich nicht starten: {e}")))?;
    if out.stdout.is_empty() {
        let why = last_line(&String::from_utf8_lossy(&out.stderr));
        return fail(format!("Videobild nicht lesbar: {why}"));
    }
    let im = image::load_from_memory_with_format(&out.stdout, ImageFormat::Pnm)?;
    Ok(flatten(&im, false))
}

fn is_animation(path: &Path) -> bool {
    let Ok(f) = std::fs::File::open(path) else {
        return false;
    };
    image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f))
        .is_ok_and(|d| d.into_frames().take(2).filter(|f| f.is_ok()).count() > 1)
}

pub fn probe(path: &Path) -> Result<Media> {
    std::fs::File::open(path)?;
    let ext = extension(path);
    let still = |im: Rgb| Media {
        path: path.to_owned(),
        is_video: false,
        width: im.w as u32,
        height: im.h as u32,
        duration: 0.0,
        fps: 0.0,
        has_audio: false,
    };
    if IMAGE_EXT.contains(&ext.as_str()) || (ext == "gif" && !is_animation(path)) {
        return load_image(path, false).map(still);
    }
    // Unbekannte Endung: am Inhalt erkennen, ob es ein Bild ist
    if !VIDEO_EXT.contains(&ext.as_str())
        && ImageReader::open(path)?
            .with_guessed_format()?
            .format()
            .is_some()
    {
        return load_image(path, false).map(still);
    }
    let out = ffmpeg()
        .args(["-nostdin", "-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| Error::Message(format!("FFmpeg lässt sich nicht starten: {e}")))?;
    let info = String::from_utf8_lossy(&out.stderr);
    let re = |r: &str| Regex::new(r).expect("fester Ausdruck");
    let video = re(r"Stream #.*Video:");
    let Some(line) = info
        .lines()
        .find(|l| video.is_match(l) && !l.contains("attached pic"))
    else {
        return fail("Diese Datei enthält weder ein lesbares Bild noch ein Video.");
    };
    let num = |s: &str| s.parse::<f64>().unwrap_or(0.0);
    let duration = re(r"Duration: (\d+):(\d+):([\d.]+)")
        .captures(&info)
        .map_or(0.0, |m| {
            num(&m[1]) * 3600.0 + num(&m[2]) * 60.0 + num(&m[3])
        });
    let fps = re(r"([\d.]+)(k?) fps")
        .captures(line)
        .or_else(|| re(r"([\d.]+)(k?) tbr").captures(line))
        .map_or(25.0, |m| {
            num(&m[1]) * if m[2].is_empty() { 1.0 } else { 1000.0 }
        });
    let im = video_frame(path, 0.0)?;
    Ok(Media {
        is_video: true,
        duration,
        fps: fps.clamp(1.0, 60.0),
        has_audio: re(r"Stream #.*Audio:").is_match(&info),
        ..still(im)
    })
}

enum Job {
    Ready(Option<Rgb>),
    Running(mpsc::Receiver<Rgb>),
}

/// Liefert die fertigen Bilder eines Videos der Reihe nach, mehrere werden parallel berechnet.
pub struct Frames {
    child: Child,
    err: Option<JoinHandle<String>>,
    settings: Settings,
    fps: f64,
    cell_w: u32,
    size: (usize, usize),
    /// Video unverändert liefern
    original: bool,
    queue: VecDeque<(f64, Job)>,
    count: u64,
    eof: bool,
    levels: Option<Levels>,
}

impl Frames {
    pub fn new(
        media: &Media,
        settings: &Settings,
        fps: f64,
        start: f64,
        original: Option<(usize, usize)>,
    ) -> Result<Self> {
        let g = convert::grid(media.width, media.height, settings);
        let size = original.unwrap_or((g.cols as usize, g.rows as usize));
        let mut child = spawn(
            ffmpeg()
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-ss",
                    &format!("{start:.3}"),
                    "-i",
                ])
                .arg(&media.path)
                .args(["-map", "0:v:0", "-vf"])
                .arg(format!("fps={fps},scale={}:{}:flags=area", size.0, size.1))
                .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )?;
        Ok(Self {
            err: child.stderr.take().map(collect),
            child,
            settings: settings.clone(),
            fps,
            cell_w: g.cell_w,
            size,
            original: original.is_some(),
            queue: VecDeque::new(),
            count: 0,
            eof: false,
            levels: None,
        })
    }

    fn read(&mut self) -> Option<Rgb> {
        let (w, h) = self.size;
        let mut data = vec![0; w * h * 3];
        self.child.stdout.as_mut()?.read_exact(&mut data).ok()?;
        Some(Rgb { w, h, data })
    }

    /// Nächstes Bild mit seiner Zeit; late(t) = true lässt ein Bild aus (None)
    pub fn next(
        &mut self,
        mut late: impl FnMut(f64) -> bool,
    ) -> Result<Option<(f64, Option<Rgb>)>> {
        while !self.eof && self.queue.len() < 16 {
            let Some(cells) = self.read() else {
                self.eof = true;
                break;
            };
            let t = self.count as f64 / self.fps;
            self.count += 1;
            let job = if self.original {
                Job::Ready(Some(cells))
            } else {
                let levels = convert::smooth_levels(
                    self.levels,
                    convert::find_levels(&cells, &self.settings),
                );
                self.levels = Some(levels);
                if late(t) {
                    Job::Ready(None)
                } else {
                    let (tx, rx) = mpsc::sync_channel(1);
                    let (s, cell_w) = (self.settings.clone(), self.cell_w);
                    rayon::spawn(move || {
                        _ = tx.send(convert::render(&cells, &s, cell_w, levels));
                    });
                    Job::Running(rx)
                }
            };
            self.queue.push_back((t, job));
        }
        if let Some((t, job)) = self.queue.pop_front() {
            let frame = match job {
                Job::Ready(f) => f,
                Job::Running(rx) => match rx.recv() {
                    Ok(f) => Some(f),
                    Err(_) => return fail("Ein Bild konnte nicht berechnet werden."),
                },
            };
            return Ok(Some((t, frame)));
        }
        let ok = self.child.wait()?.success();
        if !ok || self.count == 0 {
            let text = self
                .err
                .take()
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            return fail(format!(
                "Video konnte nicht gelesen werden: {}",
                last_line(&text)
            ));
        }
        Ok(None)
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        _ = self.child.kill();
        _ = self.child.wait();
    }
}

/// Schreibt erst in eine Zwischendatei, damit nie eine halbe Datei am Ziel liegt
fn part_file(out: &Path) -> Result<tempfile::NamedTempFile> {
    let dir = match out.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    Ok(tempfile::Builder::new()
        .prefix(".asciimera-")
        .suffix(&format!(".{}", extension(out)))
        .permissions(std::fs::Permissions::from_mode(0o666))
        .tempfile_in(dir)?)
}

fn check_target(src: &Path, out: &Path) -> Result<()> {
    if let (Ok(a), Ok(b)) = (src.canonicalize(), out.canonicalize())
        && a == b
    {
        return fail("Ziel und Original sind dieselbe Datei. Bitte einen anderen Namen wählen.");
    }
    Ok(())
}

pub fn save_image(media: &Media, s: &Settings, out: &Path) -> Result<()> {
    check_target(&media.path, out)?;
    let im = load_image(&media.path, s.light_bg)?;
    let mut tmp = part_file(out)?;
    let ext = extension(out);
    if ext == "txt" {
        tmp.write_all(convert::image_text(&im, s).as_bytes())?;
    } else {
        let r = convert::render_image(&im, s);
        let (w, h) = (r.w as u32, r.h as u32);
        let color = image::ExtendedColorType::Rgb8;
        let mut file = BufWriter::new(tmp.as_file_mut());
        if ext == "jpg" || ext == "jpeg" {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 92)
                .encode(&r.data, w, h, color)?;
        } else {
            let Some(format) = ImageFormat::from_extension(&ext) else {
                return fail(format!("Unbekanntes Format: {ext}"));
            };
            // Erst im Speicher, weil manche Formate im Ergebnis zurückspringen
            let mut buf = std::io::Cursor::new(Vec::new());
            image::write_buffer_with_format(&mut buf, &r.data, w, h, color, format)?;
            file.write_all(buf.get_ref())?;
        }
        file.flush()?;
    }
    tmp.persist(out).map_err(|e| e.error)?;
    Ok(())
}

struct Killer(Child);

impl Drop for Killer {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

/// Wandelt das ganze Video um, bei MP4 mit dem Originalton
pub fn save_video(
    media: &Media,
    s: &Settings,
    out: &Path,
    mut progress: impl FnMut(f32),
    cancelled: impl Fn() -> bool,
) -> Result<()> {
    check_target(&media.path, out)?;
    let g = convert::grid(media.width, media.height, s);
    let gif = extension(out) == "gif";
    let fps = if gif { media.fps.min(15.0) } else { media.fps };
    let total = (media.duration * fps).round().max(1.0) as f32;
    let tmp = part_file(out)?.into_temp_path();
    let mut frames = Frames::new(media, s, fps, 0.0, None)?;

    let mut cmd = ffmpeg();
    cmd.args([
        "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s",
    ])
    .arg(format!("{}x{}", g.cols * g.cell_w, g.rows * g.cell_h))
    .args(["-r", &fps.to_string(), "-i", "-"]);
    if gif {
        cmd.args([
            "-filter_complex",
            "split[a][b];[a]palettegen=stats_mode=single:max_colors=128[p];[b][p]paletteuse=new=1:dither=none",
        ]);
    } else {
        cmd.arg("-i").arg(&media.path).args([
            "-map",
            "0:v",
            "-map",
            "1:a:0?",
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ]);
    }
    let mut enc = Killer(spawn(
        cmd.arg(&tmp).stdin(Stdio::piped()).stderr(Stdio::piped()),
    )?);
    let err = enc.0.stderr.take().map(collect);
    let failed = |enc: &mut Killer| {
        _ = enc.0.kill();
        let text = err.and_then(|h| h.join().ok()).unwrap_or_default();
        fail(format!(
            "Video konnte nicht geschrieben werden: {}",
            last_line(&text)
        ))
    };
    let mut done = 0.0;
    while let Some((_, frame)) = frames.next(|_| false)? {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if let (Some(f), Some(pipe)) = (frame, enc.0.stdin.as_mut())
            && pipe.write_all(&f.data).is_err()
        {
            // FFmpeg hat aufgegeben: Meldung abwarten statt abzuschneiden
            _ = enc.0.wait();
            return failed(&mut enc);
        }
        done += 1.0;
        progress((done / total).min(0.99));
    }
    drop(enc.0.stdin.take());
    let status = loop {
        if let Some(st) = enc.0.try_wait()? {
            break st;
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if !status.success() {
        return failed(&mut enc);
    }
    tmp.persist(out).map_err(|e| e.error)?;
    progress(1.0);
    Ok(())
}
