use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use asciimera::convert::Settings;
use asciimera::{gui, media};

const HELP: &str = "\
Asciimera wandelt Bilder und Videos in ASCII um.

Aufruf:
  Asciimera [DATEI]                       Oberfläche öffnen
  Asciimera EINGABE AUSGABE [OPTIONEN]    ohne Oberfläche umwandeln

Ausgabe: Bild als .png .jpg .webp .txt, Video als .mp4 .gif

Optionen:
  --spalten ZAHL     Zeichen pro Zeile (160)
  --breite ZAHL      ungefähre Breite in Pixeln (1920)
  --zeichen TEXT     eigene Zeichen
  --farbe HEX        z. B. 00ff5a, ohne Angabe Originalfarben
  --hell             weißer Hintergrund
  --invertieren      hell und dunkel tauschen
  -h, --help         diese Hilfe
  -V, --version      Version";

struct Args {
    files: Vec<PathBuf>,
    settings: Settings,
    options: bool,
}

fn number(v: &str, name: &str, max: u32) -> Result<u32, String> {
    v.parse()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or(format!("{name} braucht eine Zahl von 1 bis {max}"))
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        files: vec![],
        settings: Settings::default(),
        options: false,
    };
    let mut args = std::env::args_os().skip(1);
    let mut only_files = false;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if only_files || !text.starts_with('-') {
            a.files.push(arg.into());
            continue;
        }
        if text == "--" {
            only_files = true;
            continue;
        }
        a.options = true;
        let (name, given) = match text.split_once('=') {
            Some((n, v)) => (n.to_owned(), Some(v.to_owned())),
            None => (text, None),
        };
        let mut value = || {
            given
                .clone()
                .or_else(|| args.next().map(|v| v.to_string_lossy().into_owned()))
                .ok_or(format!("{name} braucht einen Wert"))
        };
        let s = &mut a.settings;
        match name.as_str() {
            "--spalten" => s.cols = number(&value()?, "--spalten", 2000)?,
            "--breite" => s.width = number(&value()?, "--breite", 16000)?,
            "--zeichen" => s.charset = value()?,
            "--farbe" => {
                let v = value()?;
                let hex = v.trim_start_matches('#');
                let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
                let n = n.ok_or("Farbe bitte als sechs Hex-Ziffern angeben, z. B. 00ff5a")?;
                s.color = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
            }
            "--hell" => s.light_bg = true,
            "--invertieren" => s.invert = true,
            _ => return Err(format!("Unbekannte Option: {name}")),
        }
    }
    Ok(a)
}

fn convert(input: &Path, out: &Path, s: &Settings) -> Result<(), String> {
    static CANCEL: AtomicBool = AtomicBool::new(false);
    _ = ctrlc::set_handler(|| CANCEL.store(true, Relaxed));
    let m = media::probe(input).map_err(|e| e.to_string())?;
    let allowed = if m.is_video {
        media::VIDEO_OUT
    } else {
        media::IMAGE_OUT
    };
    if !allowed.contains(&media::extension(out).as_str()) {
        return Err(format!("Ausgabe muss enden auf: .{}", allowed.join(" .")));
    }
    if m.is_video {
        let show = |f: f32| {
            eprint!("\r{:3.0}%", f * 100.0);
            _ = std::io::stderr().flush();
        };
        let r = media::save_video(&m, s, out, show, || CANCEL.load(Relaxed));
        eprintln!();
        r
    } else {
        media::save_image(&m, s, out)
    }
    .map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let first = std::env::args().nth(1);
    match first.as_deref() {
        Some("-h" | "--help") => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("Asciimera {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let result = parse().and_then(|a| match a.files.as_slice() {
        [input, out] => convert(input, out, &a.settings),
        [] | [_] if !a.options => gui::run(a.files.into_iter().next()),
        _ => Err("Bitte genau eine Eingabe und eine Ausgabe angeben (siehe --help)".into()),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Fehler: {e}");
            ExitCode::FAILURE
        }
    }
}
