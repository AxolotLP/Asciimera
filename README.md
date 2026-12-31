# Asciimera

Wandelt Bilder in ASCII-Bilder und Videos in ASCII-Videos um. Die App läuft unter Linux (x86_64)
als einzelne AppImage-Datei.

![Asciimera zeigt einen Sonnenuntergang als farbiges ASCII-Video](docs/screenshot.png)

## Funktionen

- Bilder (PNG, JPG, WebP und weitere) als PNG, JPG, WebP oder Textdatei speichern
- Videos (MP4, MKV, WebM, MOV und weitere) und animierte GIFs als MP4 mit Originalton oder als GIF speichern
- ASCII-Video vor dem Export mit Ton in der App ansehen
- 40 bis 400 Zeichen pro Zeile, mehrere Zeichensätze oder eigene Zeichen
- Originalfarben, Schwarz-Weiß, Matrix-Grün, Bernstein oder eigene Farbe

## Herunterladen

Das fertige AppImage liegt unter [Releases](https://github.com/AxolotLP/Asciimera/releases/latest).
Ausführbar machen und starten:

```sh
chmod +x Asciimera-x86_64.AppImage
./Asciimera-x86_64.AppImage
```

## Selbst bauen

Asciimera ist in Rust geschrieben. Zum Umwandeln von Videos ruft es das mitgelieferte FFmpeg auf.

```sh
./build.sh
./Asciimera-x86_64.AppImage
```

Das Skript lädt Rust, Zig und FFmpeg in den Ordner `build/`, im System wird nichts installiert. Es braucht
`bash`, `curl`, `python3`, `desktop-file-validate` und einen C-Compiler. Zum Entwickeln genügen `cargo run` und
`cargo test`, dafür muss `ffmpeg` installiert sein.

## Kommandozeile

```sh
./Asciimera-x86_64.AppImage film.mp4 film_ascii.mp4 --spalten 200 --farbe 00ff5a
./Asciimera-x86_64.AppImage --help
```

## Lizenz

Jeder darf Asciimera kostenlos nutzen, verändern und weitergeben, auch kommerziell. **Bedingung:** Wer die App,
eine veränderte Version oder wesentliche Teile des Codes veröffentlicht, muss gut sichtbar auf
<https://github.com/AxolotLP/Asciimera> verlinken. Für Bilder und Videos, die du mit der App erstellst, gilt das nicht.
Verbindlich ist der Text in [LICENSE](LICENSE).

Das AppImage enthält FFmpeg (GPL 3 oder später) und weitere freie Software unter eigenen Lizenzen,
siehe [THIRD_PARTY.md](THIRD_PARTY.md).
