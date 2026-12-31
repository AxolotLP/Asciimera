//! Interface
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Align2, Color32, Layout, RichText, Sense, TextureHandle, vec2};
use eframe::egui::{TextureOptions, ViewportCommand};

use crate::convert::{self, CHARSETS, Rgb, Settings};
use crate::desktop::Menu;
use crate::dnd;
use crate::lang::{self, LANGUAGES, texts};
use crate::media::{self, Media};
use crate::player::{Player, Tick, Volume};

const NAME: &str = "Asciimera";
const DARK: Color32 = Color32::from_rgb(20, 22, 20);
const WIDTHS: [(&str, u32); 4] = [
    ("HD (1280)", 1280),
    ("Full HD (1920)", 1920),
    ("WQHD (2560)", 2560),
    ("4K (3840)", 3840),
];
const IMAGE_FORMATS: [&str; 4] = ["png", "jpg", "webp", "txt"];
const VIDEO_FORMATS: [&str; 2] = ["mp4", "gif"];

/// Settings as shown in the interface
#[derive(Clone, PartialEq)]
struct Form {
    cols: u32,
    charset: usize,
    own: String,
    color: usize,
    custom: [u8; 3],
    light: bool,
    auto: bool,
    invert: bool,
    brightness: i32,
    contrast: i32,
    width: usize,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            cols: 160,
            charset: 0,
            own: " .oO@".into(),
            color: 0,
            custom: [255, 90, 140],
            light: false,
            auto: true,
            invert: false,
            brightness: 0,
            contrast: 0,
            width: 1,
        }
    }
}

impl Form {
    fn settings(&self) -> Settings {
        Settings {
            cols: self.cols,
            charset: CHARSETS
                .get(self.charset)
                .copied()
                .unwrap_or(&self.own)
                .into(),
            color: match self.color {
                0 => None,
                1 if self.light => Some([0; 3]),
                1 => Some([255; 3]),
                2 => Some([0, 255, 90]),
                3 => Some([255, 176, 0]),
                _ => Some(self.custom),
            },
            light_bg: self.light,
            invert: self.invert,
            auto: self.auto,
            brightness: self.brightness,
            contrast: self.contrast,
            width: WIDTHS[self.width].1,
        }
    }
}

enum Msg {
    Open(PathBuf),
    Opened(Result<Media, String>),
    Preview(Result<(Rgb, Rgb), String>),
    Text(Result<String, String>),
    SaveTo(PathBuf),
    Saved(Result<PathBuf, media::Error>),
    DialogClosed,
    Hover(bool),
}

enum Dialog {
    Error(String),
    Saved(PathBuf),
    Quit,
}

struct Work {
    cancel: Arc<AtomicBool>,
    /// Per mille
    progress: Arc<AtomicU32>,
    video: bool,
}

/// Most recently read original, so settings take effect immediately
type Source = Arc<Mutex<Option<(PathBuf, u64, bool, Arc<Rgb>)>>>;

pub struct App {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    media: Option<Media>,
    form: Form,
    format: usize,
    original: bool,
    /// Position in the video in seconds
    time: f64,
    volume: u32,
    shared_volume: Volume,
    source: Source,
    /// (Original, ASCII)
    pictures: Option<(TextureHandle, TextureHandle)>,
    film: Option<TextureHandle>,
    player: Option<Player>,
    /// Recompute the preview once this moment is reached
    due: Option<Instant>,
    rendering: bool,
    /// Size of the preview area in physical pixels
    view: (u32, u32),
    opening: bool,
    file_dialog: bool,
    hover: bool,
    work: Option<Work>,
    dialog: Option<Dialog>,
    status: Option<(String, Instant)>,
    quitting: bool,
    listener: Option<dnd::Listener>,
    /// Set when there is no menu entry yet
    pub menu: Option<Menu>,
}

fn source_image(cache: &Source, m: &Media, t: f64, light: bool) -> Result<Arc<Rgb>, String> {
    let key = (t * 1000.0) as u64;
    let mut c = cache.lock().unwrap();
    if let Some((p, k, l, im)) = &*c
        && (p, *k, *l) == (&m.path, key, light)
    {
        return Ok(im.clone());
    }
    let im = if m.is_video {
        media::video_frame(&m.path, t)
    } else {
        media::load_image(&m.path, light)
    };
    let im = Arc::new(im.map_err(|e| e.to_string())?);
    *c = Some((m.path.clone(), key, light, im.clone()));
    Ok(im)
}

/// Size at which an image fits the area
fn fit(w: u32, h: u32, area: (u32, u32)) -> (usize, usize) {
    let k = (f64::from(area.0) / f64::from(w)).min(f64::from(area.1) / f64::from(h));
    let size = |v: u32| ((f64::from(v) * k).round() as usize).max(2);
    (size(w), size(h))
}

/// Shrinks to display size; the graphics card does the enlarging
fn shrink(im: &Rgb, area: (u32, u32)) -> Rgb {
    let (w, h) = fit(im.w as u32, im.h as u32, area);
    if w < im.w {
        convert::resize(im, w, h)
    } else {
        im.clone()
    }
}

/// The user's folder for pictures or videos
fn user_dir(kind: &str) -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| "/".into());
    let out = Command::new("xdg-user-dir").arg(kind).output().ok();
    out.map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .filter(|p| p.is_dir())
        .unwrap_or(home)
}

fn clock(t: f64) -> String {
    format!("{}:{:02}", t as u64 / 60, t as u64 % 60)
}

impl App {
    pub fn new(cc: &eframe::CreationContext, file: Option<PathBuf>) -> Self {
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();
        style(&ctx);
        let listener = wayland_display(cc).and_then(|display| {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            // SAFETY: the window owns the connection, on_exit stops the listener before it goes
            unsafe {
                dnd::Listener::new(display, move |e| {
                    _ = match e {
                        dnd::Event::Hover(h) => tx.send(Msg::Hover(h)),
                        dnd::Event::Files(f) => match f.into_iter().next() {
                            Some(p) => tx.send(Msg::Open(p)),
                            None => Ok(()),
                        },
                    };
                    ctx.request_repaint();
                })
            }
        });
        let mut app = Self {
            ctx,
            tx,
            rx,
            media: None,
            form: Form::default(),
            format: 0,
            original: false,
            time: 0.0,
            volume: 80,
            shared_volume: Arc::new(AtomicU32::new(80)),
            source: Source::default(),
            pictures: None,
            film: None,
            player: None,
            due: None,
            rendering: false,
            view: (800, 600),
            opening: false,
            file_dialog: false,
            hover: false,
            work: None,
            dialog: None,
            status: None,
            quitting: false,
            listener,
            menu: Menu::find().filter(Menu::is_missing),
        };
        if let Some(f) = file {
            app.open(f);
        }
        app
    }

    /// Works in the background, the result comes back as a message
    fn background(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn say(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), Instant::now()));
    }

    fn is_video(&self) -> bool {
        self.media.as_ref().is_some_and(|m| m.is_video)
    }

    /// Wait a moment so not every step of a slider is computed
    fn changed(&mut self) {
        self.due = Some(Instant::now() + Duration::from_millis(100));
    }

    pub fn open(&mut self, path: PathBuf) {
        if self.work.is_some() || self.opening {
            return;
        }
        self.pause();
        self.opening = true;
        self.background(move || Msg::Opened(media::probe(&path).map_err(|e| e.to_string())));
    }

    fn choose(&mut self) {
        if self.file_dialog || self.work.is_some() {
            return;
        }
        self.file_dialog = true;
        let dir = self
            .media
            .as_ref()
            .and_then(|m| Some(m.path.parent()?.to_owned()))
            .or_else(std::env::home_dir);
        self.background(move || {
            let mut exts: Vec<String> = Vec::new();
            for e in media::IMAGE_EXT.iter().chain(media::VIDEO_EXT) {
                exts.extend([(*e).to_owned(), e.to_uppercase()]);
            }
            let mut d = rfd::FileDialog::new()
                .set_title(&texts().dlg_open)
                .add_filter(&texts().filter_media, &exts)
                .add_filter(&texts().filter_all, &["*"]);
            if let Some(dir) = dir {
                d = d.set_directory(dir);
            }
            d.pick_file().map_or(Msg::DialogClosed, Msg::Open)
        });
    }

    /// Extensions offered for the current file
    fn formats(&self) -> &'static [&'static str] {
        if self.is_video() {
            &VIDEO_FORMATS
        } else {
            &IMAGE_FORMATS
        }
    }

    fn ask_save(&mut self) {
        let Some(m) = &self.media else { return };
        if self.file_dialog {
            return;
        }
        let ext = self.formats()[self.format];
        let kind = if m.is_video { "VIDEOS" } else { "PICTURES" };
        let stem = m
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.pause();
        self.file_dialog = true;
        self.background(move || {
            let picked = rfd::FileDialog::new()
                .set_title(&texts().dlg_save)
                .set_directory(user_dir(kind))
                .set_file_name(format!("{stem}_ascii.{ext}"))
                .add_filter(format_name(ext), &[ext])
                .save_file();
            picked.map_or(Msg::DialogClosed, Msg::SaveTo)
        });
    }

    pub fn save(&mut self, mut out: PathBuf) {
        let Some(m) = self.media.clone() else { return };
        if self.work.is_some() {
            return;
        }
        let allowed = if m.is_video {
            media::VIDEO_OUT
        } else {
            media::IMAGE_OUT
        };
        if !allowed.contains(&media::extension(&out).as_str()) {
            out.as_mut_os_string()
                .push(format!(".{}", self.formats()[self.format]));
            // The file dialog did not ask about this name
            if out.exists() {
                let name = out
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let text = texts().err_exists.replace("{name}", &name);
                self.dialog = Some(Dialog::Error(text));
                return;
            }
        }
        self.pause();
        let work = Work {
            cancel: Arc::default(),
            progress: Arc::default(),
            video: m.is_video,
        };
        let (cancel, progress) = (work.cancel.clone(), work.progress.clone());
        self.work = Some(work);
        let (s, ctx) = (self.form.settings(), self.ctx.clone());
        self.background(move || {
            let result = if m.is_video {
                let report = |f: f32| {
                    let new = (f * 1000.0) as u32;
                    if progress.swap(new, Relaxed) != new {
                        ctx.request_repaint();
                    }
                };
                media::save_video(&m, &s, &out, report, || cancel.load(Relaxed))
            } else {
                media::save_image(&m, &s, &out)
            };
            Msg::Saved(result.map(|()| out))
        });
    }

    pub fn mute(&mut self) {
        self.volume = 0;
        self.shared_volume.store(0, Relaxed);
    }

    fn copy_text(&mut self) {
        let Some(m) = self.media.clone() else { return };
        let (cache, s, t) = (self.source.clone(), self.form.settings(), self.time);
        self.background(move || {
            Msg::Text(
                source_image(&cache, &m, t, s.light_bg).map(|im| convert::image_text(&im, &s)),
            )
        });
    }

    fn play(&mut self) {
        let Some(m) = &self.media else { return };
        if self.time >= m.last() {
            self.time = 0.0;
        }
        let mut s = self.form.settings();
        let size = fit(m.width, m.height, self.view);
        // Render only as large as the preview needs
        s.width = s.width.min((size.0 as u32 * 3 / 2).max(480));
        let original = self.original.then_some(size);
        self.due = None;
        self.player = Some(Player::new(
            m,
            &s,
            self.time,
            original,
            self.shared_volume.clone(),
        ));
    }

    fn pause(&mut self) {
        if self.player.take().is_some() {
            // Paused frame in full quality
            self.due = Some(Instant::now());
        }
    }

    fn toggle_play(&mut self) {
        if self.player.is_some() {
            self.pause();
        } else {
            self.play();
        }
    }

    fn start_preview(&mut self) {
        let Some(m) = self.media.clone() else { return };
        self.rendering = true;
        let (cache, s, t, view) = (
            self.source.clone(),
            self.form.settings(),
            self.time,
            self.view,
        );
        self.background(move || {
            Msg::Preview(source_image(&cache, &m, t, s.light_bg).map(|im| {
                (
                    shrink(&im, view),
                    shrink(&convert::render_image(&im, &s), view),
                )
            }))
        });
    }

    fn texture(&self, name: &str, im: &Rgb) -> TextureHandle {
        let im = egui::ColorImage::from_rgb([im.w, im.h], &im.data);
        self.ctx.load_texture(name, im, TextureOptions::LINEAR)
    }

    fn receive(&mut self, msg: Msg) {
        match msg {
            Msg::Open(p) => {
                self.file_dialog = false;
                self.open(p);
            }
            Msg::Opened(r) => {
                self.opening = false;
                match r {
                    Ok(m) => {
                        if self.is_video() != m.is_video {
                            self.format = 0;
                        }
                        self.media = Some(m);
                        self.time = 0.0;
                        self.pictures = None;
                        self.film = None;
                        self.due = Some(Instant::now());
                    }
                    Err(e) => {
                        let text = format!("{}\n\n{e}", texts().err_open);
                        self.dialog = Some(Dialog::Error(text));
                    }
                }
            }
            Msg::Preview(r) => {
                self.rendering = false;
                match r {
                    Ok((a, b)) => {
                        self.pictures =
                            Some((self.texture("original", &a), self.texture("ascii", &b)));
                        if self.player.is_none() {
                            self.film = None;
                        }
                    }
                    Err(e) => self.say(format!("{}: {e}", texts().err_preview)),
                }
            }
            Msg::Text(Ok(t)) => {
                self.ctx.copy_text(t);
                self.say(&texts().copied);
            }
            Msg::Text(Err(e)) => self.say(format!("{}: {e}", texts().err_copy)),
            Msg::SaveTo(p) => {
                self.file_dialog = false;
                self.save(p);
            }
            Msg::Saved(r) => {
                self.work = None;
                if self.quitting {
                    self.ctx.send_viewport_cmd(ViewportCommand::Close);
                    return;
                }
                // An open question about quitting is moot now
                self.dialog = None;
                match r {
                    Ok(p) => self.dialog = Some(Dialog::Saved(p)),
                    Err(media::Error::Cancelled) => {
                        self.say(&texts().cancelled);
                    }
                    Err(e) => {
                        let text = format!("{}\n\n{e}", texts().err_save);
                        self.dialog = Some(Dialog::Error(text));
                    }
                }
            }
            Msg::DialogClosed => self.file_dialog = false,
            Msg::Hover(h) => self.hover = h,
        }
    }

    fn update(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.receive(msg);
        }
        // Under X11 egui reports the files itself
        let dropped = self
            .ctx
            .input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(p) = dropped {
            self.open(p);
        }
        if let Some(due) = self.due {
            let now = Instant::now();
            if now < due {
                self.ctx.request_repaint_after(due - now);
            } else if self.player.is_some() {
                self.play(); // continue at the same position with the new settings
            } else if !self.rendering && self.media.is_some() {
                self.due = None;
                self.start_preview();
            }
        }
        if let Some(p) = &mut self.player {
            match p.tick() {
                Tick::Wait => {}
                Tick::Frame(im, t) => {
                    let color = egui::ColorImage::from_rgb([im.w, im.h], &im.data);
                    match &mut self.film {
                        Some(f) => f.set(color, TextureOptions::LINEAR),
                        None => {
                            self.film =
                                Some(self.ctx.load_texture("film", color, TextureOptions::LINEAR));
                        }
                    }
                    // If the user has just jumped, their position wins
                    if self.due.is_none() {
                        self.time = t;
                    }
                }
                Tick::End(err) => {
                    let jumped = self.due.is_some();
                    self.pause();
                    if let Some(e) = err {
                        self.say(format!("{}: {e}", texts().err_play));
                    } else if !jumped {
                        self.time = self.media.as_ref().map_or(0.0, Media::last);
                    }
                }
            }
            self.ctx.request_repaint_after(Duration::from_millis(5));
        }
        if self.ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.work.is_some()
        {
            self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Quit);
        }
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &texts().preview));
        let ppp = ui.ctx().pixels_per_point();
        let view = (
            (rect.width() * ppp).max(2.0) as u32,
            (rect.height() * ppp).max(2.0) as u32,
        );
        if view != self.view {
            self.view = view;
            if self.media.is_some() {
                self.changed();
            }
        }
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 6.0, DARK);
        let still = self
            .pictures
            .as_ref()
            .map(|p| if self.original { &p.0 } else { &p.1 });
        if let Some(t) = self.film.as_ref().or(still) {
            let size = t.resolution_vec2();
            let k = (rect.width() / size.x).min(rect.height() / size.y);
            // Align to whole pixels, otherwise the characters get blurry
            let min = rect.center() - size * k / 2.0;
            let min = egui::pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            paint.image(
                t.id(),
                egui::Rect::from_min_size(min, size * k),
                uv,
                Color32::WHITE,
            );
        }
        let hover = self.hover || self.ctx.input(|i| !i.raw.hovered_files.is_empty());
        let hint = if hover {
            texts().release.as_str()
        } else if self.opening {
            &texts().opening
        } else if self.media.is_none() {
            &texts().drop_hint
        } else {
            ""
        };
        if !hint.is_empty() {
            if self.media.is_some() {
                paint.rect_filled(rect, 6.0, Color32::from_black_alpha(170));
            }
            let font = egui::FontId::proportional(17.0);
            let color = Color32::from_rgb(200, 208, 200);
            let text = paint.layout_no_wrap(hint.into(), font, color);
            paint.galley(
                Align2::CENTER_CENTER
                    .anchor_size(rect.center(), text.size())
                    .min,
                text,
                color,
            );
        }
        if hover {
            let line = egui::Stroke::new(3.0, Color32::from_rgb(0, 200, 90));
            paint.rect_stroke(rect, 6.0, line, egui::StrokeKind::Inside);
        }
        if response.clicked() {
            if self.media.is_none() {
                self.choose();
            } else if self.is_video() && self.work.is_none() {
                self.toggle_play();
            }
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        let Some(m) = self.media.clone() else { return };
        ui.add_enabled_ui(self.work.is_none(), |ui| {
            ui.horizontal(|ui| {
                let text = if self.player.is_some() {
                    &texts().pause
                } else {
                    &texts().play
                };
                if ui
                    .add(egui::Button::new(text).min_size(vec2(90.0, 28.0)))
                    .clicked()
                {
                    self.toggle_play();
                }
                let right = if m.has_audio { 240.0 } else { 100.0 };
                ui.spacing_mut().slider_width = (ui.available_width() - right).max(60.0);
                let r = ui.add(egui::Slider::new(&mut self.time, 0.0..=m.last()).show_value(false));
                r.widget_info(|| egui::WidgetInfo::slider(true, self.time, &texts().position));
                if r.changed() {
                    self.changed();
                }
                ui.label(format!("{} / {}", clock(self.time), clock(m.duration)));
                if m.has_audio {
                    speaker(ui).on_hover_text(&texts().sound);
                    ui.spacing_mut().slider_width = 90.0;
                    let r = ui.add(egui::Slider::new(&mut self.volume, 0..=100).show_value(false));
                    r.widget_info(|| {
                        egui::WidgetInfo::slider(true, self.volume.into(), &texts().sound)
                    });
                    self.shared_volume.store(self.volume, Relaxed);
                }
            });
        });
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let t = texts();
        let f = &mut self.form;
        let before = f.clone();
        row(ui, &t.columns, |ui, label| {
            ui.spacing_mut().slider_width = ui.available_width() - 58.0;
            ui.add(egui::Slider::new(&mut f.cols, 40..=400).show_value(false))
                .labelled_by(label);
            let field = egui::DragValue::new(&mut f.cols)
                .range(40..=400)
                .update_while_editing(false);
            ui.add_sized([50.0, 24.0], field)
                .labelled_by(label)
                .on_hover_text(&t.columns_hint);
        });
        let names = [
            &t.cs_standard,
            &t.cs_detailed,
            &t.cs_blocks,
            &t.cs_binary,
            &t.cs_own,
        ];
        combo(ui, &t.charset, &names, &mut f.charset);
        if f.charset == CHARSETS.len() {
            row(ui, &t.cs_own, |ui, label| {
                ui.add(egui::TextEdit::singleline(&mut f.own).desired_width(f32::INFINITY))
                    .labelled_by(label);
            });
        }
        let names = [&t.c_original, &t.c_bw, &t.c_green, &t.c_amber, &t.c_own];
        combo(ui, &t.color, &names, &mut f.color);
        if f.color == names.len() - 1 {
            row(ui, &t.shade, |ui, _| {
                ui.color_edit_button_srgb(&mut f.custom)
            });
        }
        let mut bg = usize::from(f.light);
        combo(ui, &t.background, &[&t.black, &t.white], &mut bg);
        f.light = bg == 1;
        for (name, value) in [
            (&t.brightness, &mut f.brightness),
            (&t.contrast, &mut f.contrast),
        ] {
            row(ui, name, |ui, label| {
                ui.spacing_mut().slider_width = ui.available_width();
                let slider = egui::Slider::new(value, -100..=100).show_value(false);
                let r = ui.add(slider).labelled_by(label);
                if r.on_hover_text(&t.reset_hint).double_clicked() {
                    *value = 0;
                }
            });
        }
        combo(ui, &t.width, &WIDTHS.map(|w| w.0), &mut f.width);
        ui.add_space(4.0);
        ui.checkbox(&mut f.auto, &t.auto);
        ui.checkbox(&mut f.invert, &t.invert);
        let mut changed = *f != before;
        if ui.checkbox(&mut self.original, &t.show_original).changed() && self.player.is_some() {
            changed = true;
        }
        ui.add_space(4.0);
        if ui.button(&t.reset).clicked() {
            let custom = self.form.custom;
            self.form = Form {
                custom,
                ..Form::default()
            };
            changed = true;
        }
        // Below the other button, so that one does not move under the mouse
        let add = self.menu.is_some() && ui.button(&t.menu_add).clicked();
        if changed && self.media.is_some() {
            self.changed();
        }
        if add && let Some(menu) = self.menu.take() {
            match menu.add() {
                Ok(()) => self.say(&texts().menu_added),
                Err(e) => self.dialog = Some(Dialog::Error(format!("{}\n\n{e}", t.err_save))),
            }
        }
    }

    fn language(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            globe(ui).on_hover_text(&texts().language);
            let mut index = lang::current();
            let r = egui::ComboBox::from_id_salt("language")
                .width(ui.available_width())
                .height(520.0)
                .selected_text(LANGUAGES[index].1)
                .show_ui(ui, |ui| {
                    for (i, l) in LANGUAGES.iter().enumerate() {
                        ui.selectable_value(&mut index, i, l.1);
                    }
                });
            r.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &texts().language)
            });
            if index != lang::current() {
                lang::set(index);
                lang::save();
            }
        });
    }

    fn output(&mut self, ui: &mut egui::Ui) {
        let video = self.is_video();
        let ready = self.media.is_some() && self.work.is_none();
        let wide = vec2(ui.available_width(), 30.0);
        if let Some(w) = &self.work {
            if w.video {
                let done = w.progress.load(Relaxed) as f32 / 1000.0;
                if ui
                    .add_sized(wide, egui::Button::new(&texts().cancel))
                    .clicked()
                {
                    w.cancel.store(true, Relaxed);
                }
                ui.add(egui::ProgressBar::new(done).text(format!("{:.0} %", done * 100.0)));
            } else {
                ui.spinner();
            }
        }
        ui.add_enabled_ui(ready, |ui| {
            let text = if video {
                &texts().save_video
            } else {
                &texts().save_image
            };
            let text = RichText::new(text).strong().color(Color32::WHITE);
            let button = egui::Button::new(text).fill(Color32::from_rgb(0, 122, 58));
            if ui.add_sized([wide.x, 40.0], button).clicked() {
                self.ask_save();
            }
            let text = if video {
                &texts().copy_frame
            } else {
                &texts().copy_text
            };
            if ui.add_sized(wide, egui::Button::new(text)).clicked() {
                self.copy_text();
            }
            ui.horizontal(|ui| {
                let l = ui.label(&texts().format);
                let formats = self.formats();
                egui::ComboBox::from_id_salt("format")
                    .width(ui.available_width())
                    .selected_text(format_name(formats[self.format]))
                    .show_ui(ui, |ui| {
                        for (i, f) in formats.iter().enumerate() {
                            ui.selectable_value(&mut self.format, i, format_name(f));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
        });
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        let free = self.work.is_none();
        let wide = vec2(ui.available_width(), 30.0);
        ui.add_enabled_ui(free && !self.opening, |ui| {
            if ui
                .add_sized(wide, egui::Button::new(&texts().open_file))
                .clicked()
            {
                self.choose();
            }
        });
        ui.add_space(4.0);
        match &self.media {
            None => {
                ui.label(&texts().no_file);
            }
            Some(m) => {
                let name = m.path.file_name().unwrap_or_default().to_string_lossy();
                ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
                let size = format!("{} × {}", m.width, m.height);
                let text = if m.is_video {
                    let fps = ((m.fps * 100.0).round() / 100.0).to_string();
                    texts().video_info.replace("{fps}", &fps)
                } else {
                    texts().image_info.clone()
                };
                let text = text.replace("{size}", &size);
                ui.label(text);
            }
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if let Some((text, _)) = &self.status {
                ui.label(text);
            }
            self.output(ui);
            ui.add_space(6.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.add_enabled_ui(free, |ui| self.form(ui));
                    });
            });
        });
        if self
            .status
            .as_ref()
            .is_some_and(|s| s.1.elapsed() > Duration::from_secs(6))
        {
            self.status = None;
        } else if self.status.is_some() {
            self.ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn dialogs(&mut self) {
        let Some(dialog) = &self.dialog else { return };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("dialog")).show(&self.ctx, |ui| {
            ui.set_max_width(420.0);
            match dialog {
                Dialog::Error(text) => {
                    ui.label(text);
                    ui.add_space(10.0);
                    close = ui.button("OK").clicked();
                }
                Dialog::Saved(path) => {
                    ui.label(RichText::new(&texts().saved).strong());
                    ui.label(path.display().to_string());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        close = ui.button("OK").clicked();
                        if ui.button(&texts().open).clicked() {
                            show_file(path);
                            close = true;
                        }
                    });
                }
                Dialog::Quit => {
                    ui.label(&texts().quit_ask);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button(&texts().quit_yes).clicked() {
                            if let Some(w) = &self.work {
                                w.cancel.store(true, Relaxed);
                            }
                            self.quitting = true; // clean up first, then close
                            close = true;
                        }
                        close |= ui.button(&texts().quit_no).clicked();
                    });
                }
            }
        });
        if close || modal.should_close() {
            self.dialog = None;
        }
    }
}

/// Settings row with a label column of fixed width, long labels wrap
fn row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui, egui::Id) -> R) -> R {
    ui.horizontal(|ui| {
        let size = vec2(130.0, 24.0);
        let layout = Layout::left_to_right(Align::Center);
        let label = ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_width(size.x);
            ui.add(egui::Label::new(label).wrap()).id
        });
        add(ui, label.inner)
    })
    .inner
}

fn combo(ui: &mut egui::Ui, label: &str, names: &[impl AsRef<str>], i: &mut usize) {
    row(ui, label, |ui, id| {
        egui::ComboBox::from_id_salt(id)
            .width(ui.available_width())
            .selected_text(names[*i].as_ref())
            .show_ui(ui, |ui| {
                for (n, name) in names.iter().enumerate() {
                    ui.selectable_value(i, n, name.as_ref());
                }
            })
            .response
            .labelled_by(id);
    });
}

// The interface font has no emoji, so these two symbols are drawn

fn globe(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
    let line = egui::Stroke::new(1.3, ui.visuals().text_color());
    let (c, r) = (rect.center(), 8.0);
    let paint = ui.painter();
    paint.circle_stroke(c, r, line);
    paint.add(egui::epaint::EllipseShape::stroke(
        c,
        vec2(r * 0.45, r),
        line,
    ));
    paint.hline(c.x - r..=c.x + r, c.y, line);
    response
}

fn speaker(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
    let color = ui.visuals().text_color();
    let c = rect.center();
    let paint = ui.painter();
    let body = egui::Rect::from_min_max(c + vec2(-8.0, -3.0), c + vec2(-3.0, 3.0));
    paint.rect_filled(body, 0.0, color);
    let cone = [(-5.0, 0.0), (1.0, -6.5), (1.0, 6.5)].map(|(x, y)| c + vec2(x, y));
    paint.add(egui::Shape::convex_polygon(
        cone.into(),
        color,
        egui::Stroke::NONE,
    ));
    for r in [4.0f32, 7.5] {
        let arc = (-5..=5).map(|i| c + vec2(1.0, 0.0) + r * egui::Vec2::angled(i as f32 * 0.17));
        paint.add(egui::Shape::line(
            arc.collect(),
            egui::Stroke::new(1.3, color),
        ));
    }
    response
}

fn format_name(ext: &str) -> String {
    let t = texts();
    match ext {
        "txt" => t.f_text.clone(),
        "mp4" => t.f_mp4.clone(),
        "gif" => t.f_gif.clone(),
        "png" => t.f_image.replace("{f}", "PNG"),
        "jpg" => t.f_image.replace("{f}", "JPEG"),
        _ => t.f_image.replace("{f}", "WebP"),
    }
}

fn show_file(path: &Path) {
    if let Ok(mut c) = Command::new("xdg-open").arg(path).spawn() {
        std::thread::spawn(move || c.wait());
    }
}

fn wayland_display(cc: &eframe::CreationContext) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    match cc.display_handle().ok()?.as_raw() {
        RawDisplayHandle::Wayland(h) => Some(h.display.as_ptr()),
        _ => None,
    }
}

fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        for font in s.text_styles.values_mut() {
            font.size *= 1.12;
        }
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        s.visuals.selection.bg_fill = Color32::from_rgb(0, 150, 70);
        s.visuals.selection.stroke.color = Color32::WHITE;
        s.visuals.slider_trailing_fill = true;
        s.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, Color32::from_gray(110));
    });
}

impl eframe::App for App {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        self.update();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::Panel::right("side")
            .exact_size(385.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.add_space(4.0);
                self.language(ui);
                self.side(ui);
            });
        if self.is_video() {
            egui::Panel::bottom("time")
                .show_separator_line(false)
                .show(ui, |ui| {
                    ui.add_space(2.0);
                    self.timeline(ui);
                    ui.add_space(2.0);
                });
        }
        egui::CentralPanel::default().show(ui, |ui| self.preview(ui));
        self.dialogs();
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.player = None;
        self.listener = None;
    }
}

pub fn run(file: Option<PathBuf>) -> Result<(), String> {
    lang::load();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/asciimera.png"));
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_app_id("asciimera")
        .with_inner_size([1220.0, 800.0])
        .with_min_inner_size([800.0, 560.0])
        .with_icon(icon.unwrap_or_default());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        NAME,
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc, file)))),
    )
    .map_err(|e| format!("The window cannot be opened: {e}"))
}
