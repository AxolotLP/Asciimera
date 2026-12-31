# Fremde Bestandteile

Die Lizenz in `LICENSE` gilt nur für den Code von Zeichenkino. Das AppImage enthält zusätzlich diese
eigenständigen Bestandteile unter ihren eigenen Lizenzen:

| Bestandteil | Lizenz | Quellcode |
|---|---|---|
| FFmpeg 9.0.2 (Commit `2a571b6068`, mit x264, x265 u. a.) | GPL 3 oder später | siehe unten |
| Qt 6.12.1, PySide6, Shiboken6 | LGPL 3 | <https://download.qt.io/official_releases/> und <https://code.qt.io/cgit/pyside/pyside-setup.git/> |
| CPython 3.13.18 | PSF-Lizenz | <https://github.com/astral-sh/python-build-standalone> |
| NumPy 2.6.0 | BSD-3-Clause u. a. | <https://github.com/numpy/numpy> |
| Pillow 13.0.0 | MIT-CMU | <https://github.com/python-pillow/Pillow> |
| imageio-ffmpeg 0.8.2 | BSD-2-Clause | <https://github.com/imageio/imageio-ffmpeg> |
| libxcb-cursor, -image, -render-util, -util | MIT/X11 | <https://gitlab.freedesktop.org/xorg/lib> |
| Liberation Mono | SIL OFL 1.1 | <https://github.com/liberationfonts/liberation-fonts> |

## FFmpeg

FFmpeg wird unverändert als eigenes Programm mitgeliefert und von der App nur aufgerufen.
Es ist freie Software unter der GNU General Public License, Version 3 oder später (`licenses/GPL-3.0.txt`),
und kommt ohne jede Garantie.

- Quellcode von FFmpeg: liegt bei jedem Release als `ffmpeg-2a571b6068-source.tar.gz` neben dem AppImage,
  außerdem unter <https://github.com/FFmpeg/FFmpeg/tree/2a571b6068>
- Bauskripte und Quellen der eingebundenen Bibliotheken: <https://github.com/BtbN/FFmpeg-Builds>

Mit der Umgebungsvariable `ASCII_FFMPEG=/pfad/zu/ffmpeg` verwendet die App ein anderes FFmpeg.

## Qt

Qt und PySide6 sind dynamisch eingebunden. Mit `--appimage-extract` lässt sich das AppImage entpacken,
danach können die Bibliotheken ausgetauscht werden. Lizenztexte: `licenses/LGPL-3.0.txt`, `licenses/GPL-3.0.txt`.
