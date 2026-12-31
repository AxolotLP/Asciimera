//! Bedient die echte Oberfläche ohne Fenster. Braucht FFmpeg.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use asciimera::gui::App;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

fn sample(dir: &Path, name: &str, args: &[&str]) -> PathBuf {
    let out = dir.join(name);
    let ok = Command::new("ffmpeg")
        .args(["-nostdin", "-y", "-v", "error"])
        .args(args)
        .arg(&out)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    out
}

fn start<'a>(file: Option<PathBuf>) -> Harness<'a, App> {
    Harness::builder()
        .with_size([1180.0, 760.0])
        .build_eframe(|cc| App::new(cc, file))
}

/// Echte Zeit vergehen lassen, bis die Bedingung stimmt
fn wait(h: &mut Harness<App>, what: &str, mut done: impl FnMut(&mut Harness<App>) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        h.step();
        if done(h) {
            return;
        }
        assert!(Instant::now() < end, "Zeit abgelaufen: {what}");
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn spin(h: &mut Harness<App>, secs: f32) {
    let end = Instant::now() + Duration::from_secs_f32(secs);
    wait(h, "warten", |_| Instant::now() >= end);
}

fn shot(h: &mut Harness<App>, name: &str) {
    if let Some(dir) = std::env::var_os("SHOTS") {
        h.render()
            .unwrap()
            .save(Path::new(&dir).join(name))
            .unwrap();
    }
}

fn click(h: &mut Harness<App>, label: &str) {
    h.get_by_label(label).click();
    h.step();
    h.step();
}

fn seconds(h: &Harness<App>) -> f64 {
    h.get_by_label("Stelle im Video")
        .accesskit_node()
        .numeric_value()
        .unwrap()
}

#[test]
fn picture() {
    let dir = tempfile::tempdir().unwrap();
    let img = sample(
        dir.path(),
        "bild.png",
        &["-f", "lavfi", "-i", "testsrc2=s=800x450", "-frames:v", "1"],
    );
    let mut h = start(None);
    spin(&mut h, 0.1);
    shot(&mut h, "leer.png");
    h.state_mut().open(img.clone());
    wait(&mut h, "öffnen", |h| {
        h.query_by_label("Bild, 800 × 450").is_some()
    });
    spin(&mut h, 0.6);
    shot(&mut h, "bild.png");
    click(&mut h, "Hell und dunkel tauschen");
    spin(&mut h, 0.4);
    // Speichern: fehlende Endung wird ergänzt, vorhandene Dateien bleiben
    let out = dir.path().join("neu");
    h.state_mut().save(out.clone());
    wait(&mut h, "speichern", |h| {
        h.query_by_label("Gespeichert").is_some()
    });
    shot(&mut h, "gespeichert.png");
    assert!(dir.path().join("neu.png").exists());
    click(&mut h, "OK");
    h.state_mut().save(out);
    wait(&mut h, "Warnung", |h| {
        h.query_by_label_contains("gibt es schon").is_some()
    });
    click(&mut h, "OK");
    // Original ist geschützt
    h.state_mut().save(img);
    wait(&mut h, "Schutz", |h| {
        h.query_by_label_contains("dieselbe Datei").is_some()
    });
    click(&mut h, "OK");
    let broken = dir.path().join("kaputt.mp4");
    std::fs::write(&broken, "x").unwrap();
    h.state_mut().open(broken);
    wait(&mut h, "Fehler", |h| {
        h.query_by_label_contains("konnte nicht geöffnet").is_some()
    });
}

#[test]
fn typed_columns() {
    let mut h = start(None);
    for (typed, want) in [("237", 237.0), ("7", 40.0), ("500", 400.0), ("abc", 400.0)] {
        let field = |h: &Harness<App>| {
            let all: Vec<_> = h.query_all_by_label("Zeichen pro Zeile").collect();
            all.into_iter()
                .filter(|n| n.accesskit_node().numeric_value().is_some())
                .map(|n| {
                    (
                        n.rect().center(),
                        n.accesskit_node().numeric_value().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let at = field(&h).last().unwrap().0;
        h.hover_at(at);
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.step();
        h.step();
        h.key_combination_modifiers(egui::Modifiers::COMMAND, &[egui::Key::A]);
        h.event(egui::Event::Text(typed.into()));
        h.step();
        h.key_press(egui::Key::Enter);
        h.step();
        h.step();
        for (_, value) in field(&h) {
            assert_eq!(value, want, "{typed}");
        }
    }
}

#[test]
fn video() {
    let dir = tempfile::tempdir().unwrap();
    let film = sample(
        dir.path(),
        "film.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=4",
            "-f",
            "lavfi",
            "-i",
            "sine=440:d=4",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
        ],
    );
    let mut h = start(Some(film));
    wait(&mut h, "öffnen", |h| {
        h.query_by_label("Abspielen").is_some()
    });
    h.state_mut().mute();
    click(&mut h, "Abspielen");
    wait(&mut h, "Start", |h| seconds(h) > 0.0);
    let t = Instant::now();
    spin(&mut h, 1.0);
    let (real, shown) = (t.elapsed().as_secs_f64(), seconds(&h));
    assert!((shown - real).abs() < 0.3, "{shown} statt {real}");
    shot(&mut h, "film.png");
    // Einstellungen ändern hält nicht an
    click(&mut h, "Hell und dunkel tauschen");
    spin(&mut h, 0.6);
    assert!(h.query_by_label("Pause").is_some() && seconds(&h) > shown);
    // Springen während der Wiedergabe
    let bar = h.get_by_label("Stelle im Video").rect();
    let at = egui::pos2(bar.left() + bar.width() * 0.2, bar.center().y);
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    spin(&mut h, 0.6);
    assert!((0.6..2.0).contains(&seconds(&h)), "{}", seconds(&h));
    click(&mut h, "Original in der Vorschau zeigen");
    spin(&mut h, 0.4);
    assert!(h.query_by_label("Pause").is_some());
    click(&mut h, "Pause");
    let stopped = seconds(&h);
    spin(&mut h, 0.3);
    assert_eq!(seconds(&h), stopped);
    click(&mut h, "Abspielen");
    wait(&mut h, "Ende", |h| h.query_by_label("Abspielen").is_some());
    assert!(seconds(&h) > 3.8);
    // Export abbrechen hinterlässt nichts, danach vollständig
    let out = dir.path().join("aus.mp4");
    h.state_mut().save(out.clone());
    wait(&mut h, "Export", |h| {
        h.query_by_label("Abbrechen").is_some()
    });
    spin(&mut h, 0.15);
    shot(&mut h, "export.png");
    click(&mut h, "Abbrechen");
    wait(&mut h, "Abbruch", |h| {
        h.query_by_label_contains("nichts gespeichert").is_some()
    });
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    h.state_mut().save(out.clone());
    wait(&mut h, "Export", |h| {
        h.query_by_label("Gespeichert").is_some()
    });
    assert!(out.metadata().unwrap().len() > 1000);
}

/// Bild für die README: MOTIV=video.mp4 SHOTS=docs cargo test readme -- --ignored
#[test]
#[ignore = "erzeugt nur das Bild für die README"]
fn readme() {
    let film = PathBuf::from(std::env::var_os("MOTIV").expect("MOTIV fehlt"));
    let mut h = Harness::builder()
        .with_size([1180.0, 760.0])
        .with_pixels_per_point(1.5)
        .with_render_cursor(false)
        .build_eframe(|cc| App::new(cc, Some(film)));
    wait(&mut h, "öffnen", |h| {
        h.query_by_label("Abspielen").is_some()
    });
    let bar = h
        .get_all_by_label("Zeichen pro Zeile")
        .find(|n| n.accesskit_node().numeric_value().is_some())
        .unwrap()
        .rect();
    let at = egui::pos2(bar.left() + bar.width() * 0.4, bar.center().y);
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.step();
    click(&mut h, "Abspielen");
    wait(&mut h, "Start", |h| seconds(h) > 3.0);
    h.remove_cursor();
    spin(&mut h, 0.1);
    shot(&mut h, "screenshot.png");
}
