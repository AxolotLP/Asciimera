"""Wiedergabe des ASCII-Videos in der App, Bild nach dem Ton ausgerichtet."""
import subprocess
import threading
import time
from collections import deque

from PySide6.QtCore import QObject, Qt, QTimer, Signal

import core

try:
    from PySide6.QtMultimedia import QAudio, QAudioFormat, QAudioSink, QMediaDevices
except ImportError:         # z. B. libpulse fehlt: dann ohne Ton
    QAudioSink = None

RATE = 48000 * 2 * 2        # Bytes pro Sekunde (48 kHz, Stereo, 16 Bit)


class _Run:
    """Ein Wiedergabelauf: zwei Threads füllen die Puffer für Bild und Ton."""

    def __init__(self, media, s, start, original, sound):
        self.media, self.s, self.start, self.original = media, s, start, original
        self.cond = threading.Condition()
        self.frames, self.audio = deque(), bytearray()
        self.eof = self.stopped = False
        self.audio_eof = not sound
        self.error = None
        self.clock = 0.0            # zuletzt gemessene Zeit, für das Auslassen später Bilder
        self.procs = []
        self.threads = [threading.Thread(target=self._video, daemon=True)]
        if sound:
            self.threads.append(threading.Thread(target=self._sound, daemon=True))
        for t in self.threads:
            t.start()

    def _video(self):
        skipped = 0

        def late(t):
            nonlocal skipped
            skipped = skipped + 1 if t < self.clock - 0.05 and skipped < 3 else 0
            return skipped > 0
        try:
            for item in core.ascii_frames(self.media, self.s, self.media.fps, self.start,
                                          lambda: self.stopped, late, self.original, self.procs):
                with self.cond:
                    self.cond.wait_for(lambda: self.stopped or len(self.frames) < 10)
                    if self.stopped:
                        return
                    self.frames.append(item)
        except core.Cancelled:
            pass
        except Exception as e:
            self.error = str(e)
        finally:
            self.eof = True

    def _sound(self):
        p = None
        try:
            p = subprocess.Popen(
                [core.ffmpeg(), "-nostdin", "-v", "quiet", "-ss", f"{self.start:.3f}", "-i", self.media.path,
                 "-map", "0:a:0", "-af", "aresample=async=1:first_pts=0", "-ar", "48000", "-ac", "2",
                 "-f", "s16le", "-"], stdout=subprocess.PIPE)
            self.procs.append(p)
            while not self.stopped:
                data = p.stdout.read(16384)
                if not data:
                    break
                with self.cond:
                    self.cond.wait_for(lambda: self.stopped or len(self.audio) < RATE)
                    self.audio += data
        except OSError:
            pass
        finally:
            self.audio_eof = True
            if p:
                p.kill()
                p.wait()

    def stop(self):
        with self.cond:
            self.stopped = True
            self.cond.notify_all()
        for p in list(self.procs):
            if p.poll() is None:
                p.kill()


class Player(QObject):
    frame = Signal(object)
    position = Signal(float)
    ended = Signal(str)         # Fehlertext oder leer

    def __init__(self, parent=None):
        super().__init__(parent)
        self.run = self.sink = self.io = None
        self.volume = 1.0
        self.timer = QTimer(self, interval=8, timerType=Qt.TimerType.PreciseTimer)
        self.timer.timeout.connect(self._tick)

    @property
    def playing(self):
        return self.run is not None

    def play(self, media, s, start, original=None):
        self.stop()
        if media.has_audio and QAudioSink:
            dev = QMediaDevices.defaultAudioOutput()
            fmt = QAudioFormat()
            fmt.setSampleRate(48000)
            fmt.setChannelCount(2)
            fmt.setSampleFormat(QAudioFormat.SampleFormat.Int16)
            if not dev.isNull() and dev.isFormatSupported(fmt):
                self.sink = QAudioSink(dev, fmt, self)
                self.sink.setBufferSize(RATE // 4)
                self.set_volume(self.volume)
        self.run = _Run(media, s, start, original, self.sink is not None)
        self.waiting, self.begun = True, False
        self.now = self.last = 0.0
        self.timer.start()

    def stop(self):
        self.timer.stop()
        if self.run:
            self.run.stop()
            self.run = None
        self._drop_sink()

    def set_volume(self, v):
        self.volume = v
        if self.sink:
            self.sink.setVolume(v ** 2)     # wirkt fürs Ohr gleichmäßiger

    def _drop_sink(self):
        if self.sink:
            self.sink.stop()
            self.sink.deleteLater()
        self.sink = self.io = None

    def _feed(self):
        if not self.io:
            return
        n = self.sink.bytesFree() // 4 * 4
        with self.run.cond:
            data = bytes(self.run.audio[:min(n, len(self.run.audio) // 4 * 4)])
            if data:
                done = self.io.write(data)
                del self.run.audio[:max(0, done)]
                self.run.cond.notify_all()

    def _clock(self):
        wall = time.monotonic()
        if self.io and self.sink.state() == QAudio.State.ActiveState:
            heard = self.sink.processedUSecs() / 1e6
            if heard != self.heard:
                self.heard, self.heard_at = heard, wall
                self.base = wall - heard
            elif wall - self.heard_at > 1:      # Tonausgabe hängt: ohne Ton weiter
                self._drop_sink()
        return max(self.now, wall - self.base)

    def _tick(self):
        run = self.run
        if self.waiting:
            if not run.eof and (len(run.frames) < 8 or
                                (not self.begun and not run.audio_eof and len(run.audio) < RATE // 4)):
                return
            self.waiting = False
            self.base = self.heard_at = time.monotonic()
            self.base -= self.now
            if not self.begun:
                self.begun, self.heard = True, 0.0
                if self.sink:
                    self.io = self.sink.start()
            elif self.io:
                self.sink.resume()
        self._feed()
        self.now = run.clock = self._clock()
        show = None
        with run.cond:
            while run.frames and run.frames[0][0] <= self.now:
                self.last, img = run.frames.popleft()
                show = img if img is not None else show
            empty = not run.frames
            run.cond.notify_all()
        if show is not None:
            self.frame.emit(show)
            self.position.emit(run.start + self.last)
        if self.run is not run or not empty:
            return
        if run.eof and not run.frames:
            if run.error or self.now > self.last + 1 / run.media.fps:
                self.stop()
                self.ended.emit(run.error or "")
        elif self.now > self.last + 0.3:        # Umwandlung kommt nicht nach: kurz puffern
            self.now = self.last
            self.waiting = True
            if self.io:
                self.sink.suspend()
