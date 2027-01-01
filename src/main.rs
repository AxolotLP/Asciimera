// No console window on Windows
#![windows_subsystem = "windows"]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use asciimera::convert::Settings;
use asciimera::{gui, media, system};

const HELP: &str = "\
Asciimera turns images and videos into ASCII.

Usage:
  Asciimera [FILE]                    open the interface
  Asciimera INPUT OUTPUT [OPTIONS]    convert without the interface

Output: images as .png .jpg .webp .txt, videos as .mp4 .gif

Options:
  --columns NUMBER   characters per line (160)
  --width NUMBER     approximate width in pixels (1920)
  --chars TEXT       your own characters
  --color HEX        e.g. 00ff5a, original colors if omitted
  --light            white background
  --invert           swap light and dark
  -h, --help         this help
  -V, --version      version";

struct Args {
    files: Vec<PathBuf>,
    settings: Settings,
    options: bool,
}

fn number(v: &str, name: &str, max: u32) -> Result<u32, String> {
    v.parse()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or(format!("{name} needs a number from 1 to {max}"))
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
                .ok_or(format!("{name} needs a value"))
        };
        // The German names were the only ones up to version 2.0.0
        let s = &mut a.settings;
        match name.as_str() {
            "--columns" | "--spalten" => s.cols = number(&value()?, &name, 2000)?,
            "--width" | "--breite" => s.width = number(&value()?, &name, 16000)?,
            "--chars" | "--zeichen" => s.charset = value()?,
            "--color" | "--farbe" => {
                let v = value()?;
                let hex = v.trim_start_matches('#');
                let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
                let n = n.ok_or("Please give the color as six hex digits, e.g. 00ff5a")?;
                s.color = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
            }
            "--light" | "--hell" => s.light_bg = true,
            "--invert" | "--invertieren" => s.invert = true,
            _ => return Err(format!("Unknown option: {name}")),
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
        return Err(format!("The output must end in: .{}", allowed.join(" .")));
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
    system::use_console();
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
        [] | [_] if !a.options => {
            // Without a console nobody would see the reason
            if let Err(e) = gui::run(a.files.into_iter().next()) {
                system::fatal(&e);
                std::process::exit(1);
            }
            Ok(())
        }
        _ => Err("Please give exactly one input and one output (see --help)".into()),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
