//! Shows the interface in every language and checks that everything fits.
use std::path::Path;
use std::time::{Duration, Instant};

use asciimera::gui::App;
use asciimera::lang::{self, LANGUAGES, texts};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

#[test]
fn every_language() {
    let dir = tempfile::tempdir().unwrap();
    // SAFETY: the only test in this process, no other threads are running yet
    unsafe { std::env::set_var("XDG_CONFIG_HOME", dir.path()) };
    let movie = dir.path().join("movie.mp4");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x480:r=30:d=2",
        ])
        .args([
            "-f", "lavfi", "-i", "anullsrc", "-t", "2", "-pix_fmt", "yuv420p",
        ])
        .arg(&movie)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let size = egui::vec2(1220.0, 800.0);
    let mut h = Harness::builder()
        .with_size(size)
        .build_eframe(|cc| App::new(cc, None));
    // Choosing a language in the interface applies it and remembers it
    for (i, l) in LANGUAGES.iter().enumerate().rev() {
        h.get_by_label(&texts().language).click();
        h.run_steps(3);
        h.get_by_label(l.1).scroll_to_me();
        h.run_steps(8);
        h.get_by_label(l.1).click();
        h.run_steps(4);
        assert_eq!(lang::current(), i, "{}", l.1);
        let saved = std::fs::read_to_string(dir.path().join("asciimera/language"));
        assert_eq!(saved.unwrap(), l.0);
        lang::set(0);
        lang::load();
        assert_eq!(lang::current(), i);
        h.run_steps(2);
    }
    h.state_mut().open(movie);
    let end = Instant::now() + Duration::from_secs(15);
    while h.query_by_label(&texts().play).is_none()
        || Instant::now() < end - Duration::from_secs(14)
    {
        assert!(Instant::now() < end);
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    for (i, l) in LANGUAGES.iter().enumerate() {
        lang::set(i);
        h.run_steps(4);
        for text in [
            &texts().open_file,
            &texts().play,
            &texts().save_video,
            &texts().copy_frame,
            &texts().auto,
            &texts().invert,
            &texts().show_original,
            &texts().reset,
        ] {
            let r = h.get_by_label(text).rect();
            assert!(
                r.left() >= 0.0 && r.right() <= size.x - 6.0,
                "{}: {text} {r:?}",
                l.0
            );
            assert!(r.bottom() <= size.y, "{}: {text} {r:?}", l.0);
        }
        for n in h.get_all_by(|n| n.numeric_value().is_some()) {
            let r = n.rect();
            assert!(r.right() <= size.x - 2.0, "{}: slider {r:?}", l.0);
        }
        if let Some(dir) = std::env::var_os("SHOTS") {
            let name = format!("lang_{}.png", l.0);
            h.render()
                .unwrap()
                .save(Path::new(&dir).join(name))
                .unwrap();
        }
    }
}
