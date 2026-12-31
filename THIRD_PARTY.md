# Fremde Bestandteile

Die Lizenz in `LICENSE` gilt nur für den Code von Asciimera. Das AppImage enthält zusätzlich diese
eigenständigen Bestandteile unter ihren eigenen Lizenzen:

| Bestandteil | Lizenz | Quellcode |
|---|---|---|
| FFmpeg 9.0.2 (Commit `2a571b6068`, mit x264, x265 u. a.) | GPL 3 oder später | siehe unten |
| Rust-Pakete (egui, winit, image, rayon u. a.) | überwiegend MIT oder Apache 2.0 | Liste und Lizenztexte im AppImage unter `usr/share/licenses/crates` |
| Liberation Mono | SIL OFL 1.1 | <https://github.com/liberationfonts/liberation-fonts> |

## FFmpeg

FFmpeg wird unverändert als eigenes Programm mitgeliefert und von der App nur aufgerufen.
Es ist freie Software unter der GNU General Public License, Version 3 oder später (`licenses/GPL-3.0.txt`),
und kommt ohne jede Garantie.

- Quellcode von FFmpeg: liegt bei jedem Release als `ffmpeg-2a571b6068-source.tar.gz` neben dem AppImage,
  außerdem unter <https://github.com/FFmpeg/FFmpeg/tree/2a571b6068>
- Bauskripte und Quellen der eingebundenen Bibliotheken: <https://github.com/BtbN/FFmpeg-Builds>

Mit der Umgebungsvariable `ASCII_FFMPEG=/pfad/zu/ffmpeg` verwendet die App ein anderes FFmpeg.

Mit `./Asciimera-x86_64.AppImage --appimage-extract` lässt sich das AppImage entpacken und dort alles nachlesen.
