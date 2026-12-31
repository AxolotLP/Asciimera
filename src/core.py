"""Umwandlung von Bildern und Videos in ASCII (ohne Oberfläche)."""
import os
import re
import subprocess
import tempfile
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import lru_cache
from io import BytesIO
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageOps

FONT = str(Path(__file__).parent / "LiberationMono-Bold.ttf")
IMAGE_EXT = {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".tif", ".tiff", ".avif", ".ico", ".ppm", ".tga"}
VIDEO_EXT = {".mp4", ".mkv", ".webm", ".mov", ".avi", ".m4v", ".mpg", ".mpeg", ".wmv", ".flv",
             ".ts", ".mts", ".m2ts", ".3gp", ".ogv", ".gif"}

CHARSETS = {
    "Standard": " .:-=+*#%@",
    "Detailliert": " .'`^\",:;Il!i><~+_-?][}{1)(|/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$",
    "Blöcke": " ░▒▓█",
    "Binär (0 und 1)": " 01",
}

LINE = 1.7      # Zeilenhöhe im Verhältnis zur Zeichenbreite
LUMA = np.array([0.2126, 0.7152, 0.0722], np.float32) / 255


class Cancelled(Exception):
    pass


@dataclass(frozen=True)
class Settings:
    cols: int = 160
    charset: str = CHARSETS["Standard"]
    color: tuple | None = None      # None = Originalfarben, sonst RGB
    light_bg: bool = False
    invert: bool = False
    auto: bool = True               # Kontrast automatisch spreizen
    brightness: int = 0             # -100..100
    contrast: int = 0               # -100..100
    width: int = 1920               # ungefähre Ausgabebreite in Pixeln


@dataclass(frozen=True)
class Media:
    path: str
    is_video: bool
    width: int
    height: int
    duration: float = 0.0
    fps: float = 0.0
    has_audio: bool = False


# ---------------------------------------------------------------- Zeichen

@lru_cache(maxsize=16)
def glyphs(charset: str, cell_w: int):
    """Zeichen nach Deckung sortiert: (Zeichen, Kacheln 0..255, Deckung 0..1)."""
    chars = "".join(dict.fromkeys(c for c in charset if c.isprintable())) or " @"
    if len(chars) == 1 and chars != " ":
        chars = " " + chars
    font = ImageFont.truetype(FONT, cell_w / 0.6)
    ascent, descent = font.getmetrics()
    cell_h = max(2, round(cell_w * LINE))
    top = round((cell_h - (ascent + descent)) / 2)
    tiles = []
    for c in chars:
        im = Image.new("L", (cell_w, cell_h))
        if c in "░▒▓█":     # flächig zeichnen, damit keine Lücken entstehen
            im.paste({"░": 64, "▒": 128, "▓": 191, "█": 255}[c], (0, 0, cell_w, cell_h))
        else:
            ImageDraw.Draw(im).text((0, top), c, fill=255, font=font)
        tiles.append(np.asarray(im))
    tiles = np.stack(tiles)
    cover = tiles.mean(axis=(1, 2)) / 255
    order = np.argsort(cover, kind="stable")
    cover = cover[order]
    span = cover[-1] - cover[0]
    cover = (cover - cover[0]) / span if span > 0 else np.zeros_like(cover)
    return np.array(list(chars))[order], tiles[order], cover


def grid(width: int, height: int, s: Settings):
    """(Spalten, Zeilen, Zellbreite, Zellhöhe) für ein Bild dieser Größe."""
    cell_w = max(3, round(s.width / s.cols))
    cell_h = max(2, round(cell_w * LINE))
    rows = max(1, round(height / width * s.cols * cell_w / cell_h))
    return s.cols, rows, cell_w, cell_h


def find_levels(cells: np.ndarray, s: Settings):
    """Schwarz- und Weißpunkt des Bildes (0..1)."""
    if not s.auto:
        return 0.0, 1.0
    lo, hi = np.percentile(cells @ LUMA, (1, 99))
    gap = max(0.0, 0.25 - (hi - lo))    # fast einfarbige Bilder nicht übertreiben
    hi = min(1.0, hi + gap)
    return float(max(0.0, min(lo, hi - 0.25))), float(hi)


def char_index(cells: np.ndarray, s: Settings, cover: np.ndarray, levels) -> np.ndarray:
    luma = (cells @ LUMA - levels[0]) / (levels[1] - levels[0])
    k = 1 + s.contrast / 50 if s.contrast > 0 else 1 + s.contrast / 125
    luma = np.clip((luma - 0.5) * k + 0.5 + s.brightness / 200, 0, 1)
    ink = 1 - luma if s.light_bg != s.invert else luma
    # Zeichen mit der nächstliegenden Deckung
    return np.searchsorted((cover[1:] + cover[:-1]) / 2, ink).astype(np.intp)


def render(cells: np.ndarray, s: Settings, cell_w: int, levels) -> np.ndarray:
    """Zellfarben (Zeilen, Spalten, 3) -> fertiges RGB-Bild."""
    _, tiles, cover = glyphs(s.charset, cell_w)
    idx = char_index(cells, s, cover, levels)
    rows, cols = idx.shape
    n, ch, cw = tiles.shape
    bg = 255 if s.light_bg else 0
    alpha = tiles[idx].transpose(0, 2, 1, 3).reshape(rows * ch, cols * cw)
    if s.color is not None:
        a = np.arange(256)[:, None] / 255
        lut = np.rint(bg + (np.array(s.color) - bg) * a).astype(np.uint8)
        return lut[alpha]
    col = cells.astype(np.float32)
    if not s.light_bg:      # Zeichen decken nur einen Teil der Fläche: aufhellen
        peak = np.maximum(col.max(axis=2, keepdims=True), 1)
        col = col / peak * np.minimum(peak / 255 / levels[1], 1) ** 0.4 * 255
    col = np.clip(col, 0, 255).astype(np.uint16)
    big = col.repeat(ch, axis=0).repeat(cw, axis=1)
    a = alpha[..., None].astype(np.uint16)
    if bg:
        return (255 - (255 - big) * a // 255).astype(np.uint8)
    return (big * a // 255).astype(np.uint8)


def image_cells(im: Image.Image, s: Settings):
    cols, rows, cw, _ = grid(im.width, im.height, s)
    return np.asarray(im.resize((cols, rows), Image.Resampling.BOX)), cw


def render_image(im: Image.Image, s: Settings) -> np.ndarray:
    cells, cw = image_cells(im, s)
    return render(cells, s, cw, find_levels(cells, s))


def image_text(im: Image.Image, s: Settings) -> str:
    cells, cw = image_cells(im, s)
    chars, _, cover = glyphs(s.charset, cw)
    return "\n".join("".join(r).rstrip() for r in chars[char_index(cells, s, cover, find_levels(cells, s))]) + "\n"


# ---------------------------------------------------------------- Einlesen

def ffmpeg() -> str:
    exe = os.environ.get("ASCII_FFMPEG")
    if not exe:
        import imageio_ffmpeg
        exe = imageio_ffmpeg.get_ffmpeg_exe()
    return exe


def _last_line(text: str) -> str:
    lines = [x.strip() for x in text.splitlines() if x.strip()]
    return lines[-1] if lines else "unbekannter Fehler"


def load_image(path: str, light_bg: bool = False) -> Image.Image:
    with Image.open(path) as im:
        im = ImageOps.exif_transpose(im)
        if im.mode.startswith("I;16"):
            im = Image.fromarray((np.asarray(im) >> 8).astype(np.uint8))
        if im.has_transparency_data:
            im = im.convert("RGBA")
            bg = Image.new("RGBA", im.size, "white" if light_bg else "black")
            im = Image.alpha_composite(bg, im)
        return im.convert("RGB")


def video_frame(path: str, t: float = 0.0) -> Image.Image:
    """Einzelbild in Anzeigegröße (Drehung und Pixelseitenverhältnis beachtet)."""
    r = subprocess.run(
        [ffmpeg(), "-nostdin", "-v", "error", "-ss", f"{t:.3f}", "-i", path, "-map", "0:v:0",
         "-frames:v", "1", "-vf", "scale=iw*sar:ih,setsar=1", "-f", "image2pipe", "-c:v", "ppm", "-"],
        capture_output=True)
    if not r.stdout:
        raise RuntimeError("Videobild nicht lesbar: " + _last_line(r.stderr.decode(errors="replace")))
    return Image.open(BytesIO(r.stdout)).convert("RGB")


def _is_animation(path: str) -> bool:
    try:
        with Image.open(path) as im:
            return getattr(im, "n_frames", 1) > 1
    except Exception:
        return False


def probe(path: str) -> Media:
    ext = Path(path).suffix.lower()
    if ext in IMAGE_EXT or (ext == ".gif" and not _is_animation(path)):
        im = load_image(path)
        return Media(path, False, im.width, im.height)
    if ext not in VIDEO_EXT:
        try:
            im = load_image(path)
            return Media(path, False, im.width, im.height)
        except Exception:
            pass
    info = subprocess.run([ffmpeg(), "-nostdin", "-hide_banner", "-i", path],
                          capture_output=True).stderr.decode(errors="replace")
    m = re.search(r"Duration: (\d+):(\d+):([\d.]+)", info)
    dur = int(m[1]) * 3600 + int(m[2]) * 60 + float(m[3]) if m else 0.0
    line = next((x for x in info.splitlines()
                 if re.search(r"Stream #.*Video:", x) and "attached pic" not in x), None)
    if line is None:
        raise RuntimeError("Diese Datei enthält weder ein lesbares Bild noch ein Video.")
    m = re.search(r"([\d.]+)(k?) fps", line) or re.search(r"([\d.]+)(k?) tbr", line)
    fps = float(m[1]) * (1000 if m[2] else 1) if m else 25.0
    fps = min(max(fps, 1.0), 60.0)
    im = video_frame(path)
    return Media(path, True, im.width, im.height, dur, fps, bool(re.search(r"Stream #.*Audio:", info)))


# ---------------------------------------------------------------- Speichern

def _part_path(out: str) -> str:
    p = Path(out)
    fd, name = tempfile.mkstemp(prefix=f".{p.stem}-", suffix=p.suffix, dir=p.parent)
    os.close(fd)
    os.chmod(name, 0o644)
    return name


def _check_target(src: str, out: str):
    if os.path.exists(out) and os.path.samefile(src, out):
        raise RuntimeError("Ziel und Original sind dieselbe Datei. Bitte einen anderen Namen wählen.")


def save_image(media: Media, s: Settings, out: str):
    _check_target(media.path, out)
    im = load_image(media.path, s.light_bg)
    tmp = _part_path(out)
    try:
        if out.lower().endswith(".txt"):
            Path(tmp).write_text(image_text(im, s), encoding="utf-8")
        else:
            Image.fromarray(render_image(im, s)).save(tmp)
        os.replace(tmp, out)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)


def ascii_frames(media: Media, s: Settings, fps: float, start: float = 0.0, cancelled=lambda: False,
                 late=lambda t: False, original=None, procs=None):
    """Liefert (Zeit, fertiges RGB-Bild) der Reihe nach.

    Für die Wiedergabe: late(t) lässt ein Bild aus (None), original=(Breite, Höhe) liefert das
    unveränderte Video, procs sammelt den FFmpeg-Prozess zum Abbrechen von außen."""
    cols, rows, cw, _ = grid(media.width, media.height, s)
    glyphs(s.charset, cw)       # vor dem Start der Threads berechnen
    if original:
        cols, rows = original
    size = cols * rows * 3
    with tempfile.TemporaryFile() as err, \
            ThreadPoolExecutor(max(2, min(8, (os.cpu_count() or 4) // 2))) as pool:
        dec = subprocess.Popen(
            [ffmpeg(), "-nostdin", "-v", "error", "-ss", f"{start:.3f}", "-i", media.path, "-map", "0:v:0",
             "-vf", f"fps={fps},scale={cols}:{rows}:flags=area", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
            stdout=subprocess.PIPE, stderr=err)
        if procs is not None:
            procs.append(dec)
        try:
            queue, count, eof, levels = deque(), 0, False, None
            while queue or not eof:
                while not eof and len(queue) < 16:
                    if cancelled():
                        raise Cancelled
                    raw = dec.stdout.read(size)
                    if len(raw) < size:
                        eof = True
                        break
                    t = count / fps
                    count += 1
                    cells = np.frombuffer(raw, np.uint8).reshape(rows, cols, 3)
                    if original:
                        queue.append((t, lambda c=cells: c))
                        continue
                    now = find_levels(cells, s)     # zeitlich geglättet, damit nichts flackert
                    levels = now if levels is None else tuple(a + (b - a) * 0.15 for a, b in zip(levels, now))
                    queue.append((t, (lambda: None) if late(t) else
                                  pool.submit(render, cells, s, cw, levels).result))
                if queue:
                    t, get = queue.popleft()
                    yield t, get()
            if cancelled():
                raise Cancelled
            if dec.wait() != 0 or count == 0:
                err.seek(0)
                raise RuntimeError("Video konnte nicht gelesen werden: "
                                   + _last_line(err.read().decode(errors="replace")))
        finally:
            if dec.poll() is None:
                dec.kill()
            dec.wait()
            dec.stdout.close()


def save_video(media: Media, s: Settings, out: str, progress=lambda f: None, cancelled=lambda: False):
    """Wandelt das ganze Video um; der Ton wird bei MP4 übernommen."""
    _check_target(media.path, out)
    cols, rows, cw, ch = grid(media.width, media.height, s)
    gif = out.lower().endswith(".gif")
    fps = min(media.fps, 15.0) if gif else media.fps
    total = max(1, round(media.duration * fps))
    exe = ffmpeg()
    tmp = _part_path(out)
    enc_cmd = [exe, "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
               "-s", f"{cols * cw}x{rows * ch}", "-r", f"{fps}", "-i", "-"]
    if gif:
        enc_cmd += ["-filter_complex", "split[a][b];[a]palettegen=stats_mode=single:max_colors=128[p];"
                    "[b][p]paletteuse=new=1:dither=none", tmp]
    else:
        enc_cmd += ["-i", media.path, "-map", "0:v", "-map", "1:a:0?",
                    "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv",
                    "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
                    "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
                    "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", tmp]
    enc = None
    with tempfile.TemporaryFile() as enc_err:
        def failed():
            enc_err.seek(0)
            return RuntimeError("Video konnte nicht geschrieben werden: "
                                + _last_line(enc_err.read().decode(errors="replace")))
        frames = ascii_frames(media, s, fps, cancelled=cancelled)
        try:
            enc = subprocess.Popen(enc_cmd, stdin=subprocess.PIPE, stderr=enc_err)
            for done, (_, image) in enumerate(frames, 1):
                if cancelled():
                    raise Cancelled
                try:
                    enc.stdin.write(image)
                except BrokenPipeError:
                    raise failed() from None
                progress(min(done / total, 0.99))
            enc.stdin.close()
            while True:
                try:
                    code = enc.wait(0.2)
                    break
                except subprocess.TimeoutExpired:
                    if cancelled():
                        raise Cancelled from None
            if code != 0:
                raise failed()
            os.replace(tmp, out)
            progress(1.0)
        finally:
            frames.close()
            if enc and enc.poll() is None:
                enc.kill()
                enc.wait()
            if os.path.exists(tmp):
                os.unlink(tmp)
