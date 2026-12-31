"""ASCII-Wandler: Oberfläche und Kommandozeile."""
import argparse
import sys
import threading
from dataclasses import replace
from pathlib import Path

import core

APP = "ASCII-Wandler"
COLORS = {
    "Originalfarben": None,
    "Schwarz-Weiß": "bw",
    "Matrix-Grün": (0, 255, 90),
    "Bernstein": (255, 176, 0),
    "Eigene Farbe …": "custom",
}
WIDTHS = {"HD (1280)": 1280, "Full HD (1920)": 1920, "WQHD (2560)": 2560, "4K (3840)": 3840}


def cli(argv):
    p = argparse.ArgumentParser(prog="ASCII-Wandler", description="Bilder und Videos in ASCII umwandeln")
    p.add_argument("eingabe")
    p.add_argument("ausgabe", help="Bild: .png .jpg .webp .txt / Video: .mp4 .gif")
    p.add_argument("--spalten", type=int, default=160)
    p.add_argument("--breite", type=int, default=1920)
    p.add_argument("--zeichen", default=core.CHARSETS["Standard"])
    p.add_argument("--farbe", help="z. B. 00ff5a, ohne Angabe Originalfarben")
    p.add_argument("--hell", action="store_true", help="weißer Hintergrund")
    p.add_argument("--invertieren", action="store_true")
    a = p.parse_args(argv)
    if a.spalten < 1 or a.breite < 1:
        p.error("Spalten und Breite müssen größer als 0 sein")
    try:
        color = tuple(bytes.fromhex(a.farbe.lstrip("#"))) if a.farbe else None
        if color is not None and len(color) != 3:
            raise ValueError
    except ValueError:
        p.error("Farbe bitte als sechs Hex-Ziffern angeben, z. B. 00ff5a")
    s = core.Settings(cols=a.spalten, charset=a.zeichen, color=color, light_bg=a.hell,
                      invert=a.invertieren, width=a.breite)
    try:
        media = core.probe(a.eingabe)
        allowed = (".mp4", ".gif") if media.is_video else (".png", ".jpg", ".jpeg", ".webp", ".txt")
        if Path(a.ausgabe).suffix.lower() not in allowed:
            p.error("Ausgabe muss enden auf: " + " ".join(allowed))
        if media.is_video:
            core.save_video(media, s, a.ausgabe, lambda f: print(f"\r{f:4.0%}", end="", file=sys.stderr))
            print(file=sys.stderr)
        else:
            core.save_image(media, s, a.ausgabe)
    except (RuntimeError, OSError) as e:
        sys.exit(f"Fehler: {e}")


def gui(start_file=None):
    from PySide6.QtCore import QLibraryInfo, QLocale, QObject, QStandardPaths, Qt, QTimer, QTranslator, QUrl, Signal
    from PySide6.QtGui import QColor, QDesktopServices, QIcon, QImage, QPainter, QPixmap
    from PySide6.QtWidgets import (
        QApplication, QCheckBox, QColorDialog, QComboBox, QFileDialog, QFormLayout, QHBoxLayout, QLabel,
        QLineEdit, QMainWindow, QMessageBox, QProgressBar, QPushButton, QSlider, QSpinBox, QVBoxLayout, QWidget)

    from player import Player

    class Bus(QObject):
        opened = Signal(object, object)         # Media, Fehler
        preview = Signal(int, object, object)   # Nummer, (Original, ASCII), Fehler
        progress = Signal(float)
        saved = Signal(str, object)             # Ziel, Fehler

    class Preview(QWidget):
        """Zeigt das Bild eingepasst."""
        clicked = Signal()

        def __init__(self):
            super().__init__()
            self.pix = None
            self.setMinimumSize(420, 320)

        def show_array(self, arr):
            h, w, _ = arr.shape
            self.pix = QPixmap.fromImage(QImage(arr.tobytes(), w, h, w * 3, QImage.Format.Format_RGB888))
            self.update()

        def mousePressEvent(self, e):
            if e.button() == Qt.MouseButton.LeftButton:
                self.clicked.emit()

        def paintEvent(self, _):
            p = QPainter(self)
            p.fillRect(self.rect(), QColor("#141614"))
            if self.pix is None:
                p.setPen(QColor("#c8d0c8"))
                p.drawText(self.rect(), Qt.AlignmentFlag.AlignCenter,
                           "Bild oder Video hierher ziehen\noder klicken, um eine Datei zu öffnen")
                return
            ratio = self.devicePixelRatioF()
            pm = self.pix.scaled(self.size() * ratio, Qt.AspectRatioMode.KeepAspectRatio,
                                 Qt.TransformationMode.SmoothTransformation)
            pm.setDevicePixelRatio(ratio)
            size = pm.deviceIndependentSize()
            p.drawPixmap(int((self.width() - size.width()) / 2), int((self.height() - size.height()) / 2), pm)

    class Window(QMainWindow):
        def __init__(self):
            super().__init__()
            self.setWindowTitle(APP)
            self.resize(1180, 740)
            self.setAcceptDrops(True)
            self.media = None
            self.custom = (255, 90, 140)
            self.seq = 0
            self.rendering = False
            self.dirty = False
            self.images = None
            self.source = None          # (Schlüssel, Originalbild), nur vom Vorschau-Thread benutzt
            self.cancel = threading.Event()
            self.worker = None
            self.closing = False

            self.bus = Bus()
            self.bus.opened.connect(self.on_opened)
            self.bus.preview.connect(self.on_preview)
            self.bus.progress.connect(lambda f: self.bar.setValue(round(f * 1000)))
            self.bus.saved.connect(self.on_saved)
            self.timer = QTimer(self, singleShot=True, interval=120)
            self.timer.timeout.connect(self.start_preview)

            self.view = Preview()
            self.view.clicked.connect(self.view_clicked)
            self.player = Player(self)
            self.player.frame.connect(self.view.show_array)
            self.player.position.connect(self.on_position)
            self.player.ended.connect(self.on_ended)
            self.play_btn = QPushButton("Abspielen", clicked=self.toggle_play)
            self.volume = QSlider(Qt.Orientation.Horizontal, maximum=100, value=80, toolTip="Lautstärke")
            self.volume.setFixedWidth(90)
            self.volume.valueChanged.connect(lambda v: self.player.set_volume(v / 100))
            self.player.set_volume(0.8)
            self.volume_label = QLabel("Ton")
            self.time = QSlider(Qt.Orientation.Horizontal, singleStep=1000, pageStep=5000)     # Millisekunden
            self.time.valueChanged.connect(self.changed)
            self.time_label = QLabel()
            self.time_row = QWidget()
            tr = QHBoxLayout(self.time_row)
            tr.setContentsMargins(0, 0, 0, 0)
            for w in (self.play_btn, self.time, self.time_label, self.volume_label, self.volume):
                tr.addWidget(w)
            self.time_row.hide()
            left = QVBoxLayout()
            left.addWidget(self.view, 1)
            left.addWidget(self.time_row)

            self.open_btn = QPushButton("Datei öffnen …", clicked=self.choose)
            self.info = QLabel("Noch keine Datei geöffnet", wordWrap=True)
            self.cols = QSlider(Qt.Orientation.Horizontal, minimum=40, maximum=400, value=160)
            self.cols_box = QSpinBox(minimum=40, maximum=400, value=160, toolTip="40 bis 400, mehr = feiner")
            self.cols.valueChanged.connect(self.cols_box.setValue)
            self.cols_box.valueChanged.connect(self.cols.setValue)
            cols_row = QHBoxLayout()
            cols_row.addWidget(self.cols, 1)
            cols_row.addWidget(self.cols_box)
            self.charset = QComboBox()
            self.charset.addItems([*core.CHARSETS, "Eigene Zeichen"])
            self.own = QLineEdit(" .oO@", placeholderText="Zeichen eingeben")
            self.color = QComboBox()
            self.color.addItems(COLORS)
            self.color.activated.connect(self.pick_color)
            self.bg = QComboBox()
            self.bg.addItems(["Schwarz", "Weiß"])
            self.bright = QSlider(Qt.Orientation.Horizontal, minimum=-100, maximum=100)
            self.contrast = QSlider(Qt.Orientation.Horizontal, minimum=-100, maximum=100)
            self.auto = QCheckBox("Kontrast automatisch anpassen", checked=True)
            self.invert = QCheckBox("Hell und dunkel tauschen")
            self.width_box = QComboBox()
            self.width_box.addItems(WIDTHS)
            self.width_box.setCurrentIndex(1)
            self.original = QCheckBox("Original in der Vorschau zeigen")
            self.original.toggled.connect(self.toggle_original)

            self.form = QFormLayout()
            self.form.addRow("Zeichen pro Zeile", cols_row)
            self.form.addRow("Zeichensatz", self.charset)
            self.form.addRow("Eigene Zeichen", self.own)
            self.form.addRow("Farbe", self.color)
            self.form.addRow("Hintergrund", self.bg)
            self.form.addRow("Helligkeit", self.bright)
            self.form.addRow("Kontrast", self.contrast)
            self.form.addRow("", self.auto)
            self.form.addRow("", self.invert)
            self.form.addRow("Ausgabebreite", self.width_box)

            self.reset_btn = QPushButton("Einstellungen zurücksetzen", clicked=self.reset)
            self.copy_btn = QPushButton("Als Text kopieren", clicked=self.copy_text)
            self.save_btn = QPushButton("Speichern …", clicked=self.save)
            self.save_btn.setMinimumHeight(40)
            self.bar = QProgressBar(maximum=1000)
            self.bar.hide()
            self.cancel_btn = QPushButton("Abbrechen", clicked=self.cancel.set)
            self.cancel_btn.hide()

            self.panel = QWidget()
            pv = QVBoxLayout(self.panel)
            pv.setContentsMargins(0, 0, 0, 0)
            pv.addLayout(self.form)
            pv.addWidget(self.original)
            pv.addWidget(self.reset_btn)
            side = QWidget()
            side.setFixedWidth(340)
            right = QVBoxLayout(side)
            right.setContentsMargins(0, 0, 0, 0)
            right.addWidget(self.open_btn)
            right.addWidget(self.info)
            right.addWidget(self.panel)
            right.addStretch()
            for w in (self.copy_btn, self.save_btn, self.bar, self.cancel_btn):
                right.addWidget(w)
            root = QWidget()
            layout = QHBoxLayout(root)
            layout.addLayout(left, 1)
            layout.addWidget(side)
            self.setCentralWidget(root)

            for w in (self.cols, self.bright, self.contrast):
                w.valueChanged.connect(self.changed)
            for w in (self.charset, self.color, self.bg, self.width_box):
                w.currentIndexChanged.connect(self.changed)
            self.own.textChanged.connect(self.changed)
            self.auto.toggled.connect(self.changed)
            self.invert.toggled.connect(self.changed)
            self.changed()
            self.update_buttons()

        # ---- Einstellungen
        def settings(self):
            light = self.bg.currentIndex() == 1
            color = COLORS[self.color.currentText()]
            if color == "bw":
                color = (0, 0, 0) if light else (255, 255, 255)
            elif color == "custom":
                color = self.custom
            return core.Settings(
                cols=self.cols.value(),
                charset=core.CHARSETS.get(self.charset.currentText()) or self.own.text(),
                color=color, light_bg=light, invert=self.invert.isChecked(),
                auto=self.auto.isChecked(),
                brightness=self.bright.value(), contrast=self.contrast.value(),
                width=WIDTHS[self.width_box.currentText()])

        def pick_color(self, _):
            if COLORS[self.color.currentText()] == "custom":
                c = QColorDialog.getColor(QColor(*self.custom), self, "Schriftfarbe wählen")
                if c.isValid():
                    self.custom = (c.red(), c.green(), c.blue())
                    self.changed()

        def reset(self):
            self.cols.setValue(160)
            for w in (self.charset, self.color, self.bg):
                w.setCurrentIndex(0)
            self.width_box.setCurrentIndex(1)
            self.bright.setValue(0)
            self.contrast.setValue(0)
            self.auto.setChecked(True)
            self.invert.setChecked(False)

        def position(self):
            return self.time.value() / 1000 if self.media.is_video else 0.0

        def changed(self, *_):
            self.form.setRowVisible(self.own, self.charset.currentText() not in core.CHARSETS)
            if self.media:
                self.show_time()
                self.timer.start()

        def show_time(self):
            if self.media.is_video:
                fmt = lambda t: f"{int(t) // 60}:{int(t) % 60:02d}"
                self.time_label.setText(f"{fmt(self.position())} / {fmt(self.media.duration)}")

        # ---- Wiedergabe
        def view_clicked(self):
            if not self.media:
                self.choose()
            elif self.media.is_video and not self.worker:
                self.toggle_play()

        def toggle_play(self):
            if self.player.playing:
                self.stop_play()
                self.start_preview()        # angehaltenes Bild in voller Qualität
            else:
                if self.time.value() >= self.time.maximum():
                    self.time.setValue(0)
                self.play()

        def play(self):
            self.timer.stop()
            m, s = self.media, self.settings()
            # Nur so groß rechnen, wie die Vorschau es braucht
            room = self.view.size() * self.view.devicePixelRatioF()
            fit = min(room.width() / m.width, room.height() / m.height)
            original = (max(2, round(m.width * fit)), max(2, round(m.height * fit))) \
                if self.original.isChecked() else None
            s = replace(s, width=min(s.width, max(480, round(m.width * fit * 1.5))))
            self.player.play(m, s, self.position(), original)
            self.play_btn.setText("Pause")

        def stop_play(self):
            self.player.stop()
            self.play_btn.setText("Abspielen")

        def on_position(self, t):
            # Läuft der Timer, hat der Nutzer gerade gesprungen: neue Stelle nicht überschreiben
            if not self.time.isSliderDown() and not self.timer.isActive():
                self.time.blockSignals(True)
                self.time.setValue(round(t * 1000))
                self.time.blockSignals(False)
                self.show_time()

        def on_ended(self, err):
            self.stop_play()
            if self.timer.isActive():
                return
            if err:
                self.statusBar().showMessage(f"Wiedergabe nicht möglich: {err}", 8000)
            else:
                self.time.blockSignals(True)
                self.time.setValue(self.time.maximum())
                self.time.blockSignals(False)
                self.show_time()
            self.start_preview()

        def toggle_original(self, *_):
            if self.player.playing:
                self.play()
            else:
                self.show_images()

        def update_buttons(self):
            busy = self.worker is not None
            ready = self.media is not None and not busy
            self.panel.setEnabled(not busy)
            self.open_btn.setEnabled(not busy)
            self.time_row.setEnabled(not busy)
            self.save_btn.setEnabled(ready)
            self.copy_btn.setEnabled(ready)
            self.copy_btn.setText("Dieses Bild als Text kopieren" if self.media and self.media.is_video
                                  else "Als Text kopieren")
            self.save_btn.setText("ASCII-Video speichern …" if self.media and self.media.is_video
                                  else "ASCII-Bild speichern …")
            self.bar.setVisible(busy)
            self.cancel_btn.setVisible(busy and self.media is not None and self.media.is_video)

        # ---- Öffnen
        def choose(self):
            if self.worker:
                return
            pat = " ".join("*" + e for e in sorted(core.IMAGE_EXT | core.VIDEO_EXT))
            pat += " " + pat.upper()
            start = str(Path(self.media.path).parent) if self.media else str(Path.home())
            path, _ = QFileDialog.getOpenFileName(self, "Bild oder Video öffnen", start,
                                                  f"Bilder und Videos ({pat});;Alle Dateien (*)")
            if path:
                self.open(path)

        def open(self, path):
            self.stop_play()
            self.info.setText("Wird geöffnet …")
            self.open_btn.setEnabled(False)

            def run():
                try:
                    self.bus.opened.emit(core.probe(path), None)
                except Exception as e:
                    self.bus.opened.emit(None, str(e))
            threading.Thread(target=run, daemon=True).start()

        def on_opened(self, media, err):
            if err:
                self.update_buttons()
                self.info.setText(self.describe() if self.media else "Noch keine Datei geöffnet")
                QMessageBox.warning(self, APP, f"Die Datei konnte nicht geöffnet werden.\n\n{err}")
                return
            self.media = media
            self.info.setText(self.describe())
            self.time_row.setVisible(media.is_video)
            for w in (self.volume_label, self.volume):
                w.setVisible(media.has_audio)
            # Das letzte Bild liegt kurz vor dem Ende der Datei
            last = max(0.0, media.duration - 2 / media.fps - 0.05) if media.is_video else 0.0
            self.images = None
            self.time.setValue(0)
            self.time.setMaximum(int(last * 1000))
            self.update_buttons()
            self.changed()

        def describe(self):
            m = self.media
            extra = f", {m.fps:g} Bilder/s" if m.is_video else ""
            return f"{Path(m.path).name}\n{'Video' if m.is_video else 'Bild'}, {m.width} × {m.height}{extra}"

        def dragEnterEvent(self, e):
            if not self.worker and any(u.isLocalFile() for u in e.mimeData().urls()):
                e.acceptProposedAction()

        def dropEvent(self, e):
            self.open(next(u.toLocalFile() for u in e.mimeData().urls() if u.isLocalFile()))

        # ---- Vorschau (immer höchstens eine Berechnung gleichzeitig)
        def start_preview(self):
            if self.player.playing:     # Einstellung oder Stelle geändert: dort weiterspielen
                self.play()
                return
            if self.rendering:
                self.dirty = True
                return
            self.rendering, self.dirty = True, False
            self.seq += 1
            seq, media, s, t = self.seq, self.media, self.settings(), self.position()

            def run():
                try:
                    key = (media, t, s.light_bg)
                    if self.source is None or self.source[0] != key:
                        im = core.video_frame(media.path, t) if media.is_video \
                            else core.load_image(media.path, s.light_bg)
                        self.source = (key, im)
                    im = self.source[1]
                    small = im.copy()
                    small.thumbnail((1920, 1920))
                    self.bus.preview.emit(seq, (core.np.asarray(small), core.render_image(im, s)), None)
                except Exception as e:
                    self.bus.preview.emit(seq, None, str(e))
            threading.Thread(target=run, daemon=True).start()

        def on_preview(self, seq, images, err):
            self.rendering = False
            if err:
                self.statusBar().showMessage(f"Vorschau nicht möglich: {err}", 8000)
            else:
                self.images = images
                if not self.player.playing:
                    self.show_images()
            if self.dirty:
                self.start_preview()

        def show_images(self, *_):
            if self.images:
                self.view.show_array(self.images[0 if self.original.isChecked() else 1])

        # ---- Ausgabe
        def copy_text(self):
            try:
                m, s = self.media, self.settings()
                im = core.video_frame(m.path, self.position()) if m.is_video else core.load_image(m.path, s.light_bg)
                QApplication.clipboard().setText(core.image_text(im, s))
                self.statusBar().showMessage("Text in die Zwischenablage kopiert", 5000)
            except Exception as e:
                QMessageBox.warning(self, APP, f"Kopieren hat nicht geklappt.\n\n{e}")

        def save(self):
            if self.player.playing:
                self.toggle_play()
            m = self.media
            if m.is_video:
                filters = {"MP4-Video mit Ton (*.mp4)": (".mp4",), "GIF-Animation ohne Ton (*.gif)": (".gif",)}
                place = QStandardPaths.StandardLocation.MoviesLocation
            else:
                filters = {"PNG-Bild (*.png)": (".png",), "JPEG-Bild (*.jpg *.jpeg)": (".jpg", ".jpeg"),
                           "WebP-Bild (*.webp)": (".webp",), "Textdatei (*.txt)": (".txt",)}
                place = QStandardPaths.StandardLocation.PicturesLocation
            folder = Path(QStandardPaths.writableLocation(place) or Path.home())
            if not folder.is_dir():
                folder = Path.home()
            first = next(iter(filters.values()))[0]
            out, chosen = QFileDialog.getSaveFileName(
                self, "Speichern unter", str(folder / f"{Path(m.path).stem}_ascii{first}"), ";;".join(filters))
            if not out:
                return
            exts = filters.get(chosen, (first,))
            known = {e for v in filters.values() for e in v}
            if Path(out).suffix.lower() not in known:
                out += exts[0]
            elif Path(out).suffix.lower() not in exts and exts[0] != first:
                out = str(Path(out).with_suffix(exts[0]))   # anderes Format in der Liste gewählt
            else:
                exts = None
            if exts and Path(out).exists() and QMessageBox.question(
                    self, APP, f"{Path(out).name} gibt es schon. Ersetzen?") != QMessageBox.StandardButton.Yes:
                return
            self.start_save(out)

        def start_save(self, out):
            self.stop_play()
            m, s = self.media, self.settings()
            self.cancel.clear()
            self.bar.setMaximum(1000 if m.is_video else 0)
            self.bar.setValue(0)

            def run():
                try:
                    if m.is_video:
                        core.save_video(m, s, out, self.bus.progress.emit, self.cancel.is_set)
                    else:
                        core.save_image(m, s, out)
                    self.bus.saved.emit(out, None)
                except core.Cancelled:
                    self.bus.saved.emit("", None)
                except Exception as e:
                    self.bus.saved.emit(out, str(e))
            self.worker = threading.Thread(target=run, daemon=True)
            self.update_buttons()
            self.worker.start()

        def on_saved(self, out, err):
            self.worker = None
            self.update_buttons()
            if self.closing:
                self.close()
            elif err:
                QMessageBox.warning(self, APP, f"Speichern hat nicht geklappt.\n\n{err}")
            elif not out:
                self.statusBar().showMessage("Abgebrochen, es wurde nichts gespeichert", 6000)
            else:
                box = QMessageBox(QMessageBox.Icon.Information, APP, f"Gespeichert:\n{out}",
                                  QMessageBox.StandardButton.Ok, self)
                show = box.addButton("Öffnen", QMessageBox.ButtonRole.ActionRole)
                box.exec()
                if box.clickedButton() is show:
                    QDesktopServices.openUrl(QUrl.fromLocalFile(out))

        def closeEvent(self, e):
            if self.worker:
                if not self.closing and QMessageBox.question(
                        self, APP, "Die Umwandlung läuft noch. Abbrechen und beenden?"
                ) != QMessageBox.StandardButton.Yes:
                    e.ignore()
                    return
                if self.worker:         # erst aufräumen, dann schließt on_saved das Fenster
                    self.closing = True
                    self.cancel.set()
                    e.ignore()
                    return
            self.stop_play()
            e.accept()

    app = QApplication(sys.argv[:1])
    QLocale.setDefault(QLocale(QLocale.Language.German))
    tr = QTranslator(app)       # deutsche Beschriftung für Ja, Nein, Abbrechen usw.
    if tr.load("qtbase_de", QLibraryInfo.path(QLibraryInfo.LibraryPath.TranslationsPath)):
        app.installTranslator(tr)
    app.setApplicationName(APP)
    app.setDesktopFileName("ascii-wandler")
    app.setWindowIcon(QIcon(str(Path(__file__).parent / "ascii-wandler.png")))
    win = Window()
    win.show()
    if start_file:
        win.open(start_file)
    return app, win


if __name__ == "__main__":
    args = sys.argv[1:]
    if len(args) >= 2 or (args and args[0] in ("-h", "--help")):
        cli(args)
    else:
        app, win = gui(args[0] if args else None)
        sys.exit(app.exec())
