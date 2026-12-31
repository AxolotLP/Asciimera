# Zeichenkino

Wandelt Bilder in ASCII-Bilder und Videos in ASCII-Videos um. Die App selbst heißt **ASCII-Wandler**
und läuft unter Linux (x86_64) als einzelne AppImage-Datei.

![ASCII-Wandler spielt ein Testvideo als ASCII ab](docs/screenshot.png)

## Funktionen

- Bilder (PNG, JPG, WebP und weitere) als PNG, JPG, WebP oder Textdatei speichern
- Videos (MP4, MKV, WebM, MOV und weitere) und animierte GIFs als MP4 mit Originalton oder als GIF speichern
- ASCII-Video vor dem Export mit Ton in der App ansehen
- 40 bis 400 Zeichen pro Zeile, mehrere Zeichensätze oder eigene Zeichen
- Originalfarben, Schwarz-Weiß, Matrix-Grün, Bernstein oder eigene Farbe

## Herunterladen

Das fertige AppImage liegt unter [Releases](https://github.com/AxolotLP/zeichenkino/releases/latest).
Ausführbar machen und starten:

```sh
chmod +x ASCII-Wandler-x86_64.AppImage
./ASCII-Wandler-x86_64.AppImage
```

## AppImage selbst bauen

```sh
./build.sh
./ASCII-Wandler-x86_64.AppImage
```

Das Skript lädt Python, Qt und FFmpeg selbst herunter. Es braucht `bash`, `curl`, `desktop-file-validate`
und die xcb-Bibliotheken `libxcb-cursor`, `-image`, `-render-util` und `-util` unter `/usr/lib`
(Pfad wie bei Arch Linux; auf anderen Distributionen in `build.sh` anpassen).

## Kommandozeile

```sh
./ASCII-Wandler-x86_64.AppImage film.mp4 film_ascii.mp4 --spalten 200 --farbe 00ff5a
./ASCII-Wandler-x86_64.AppImage --help
```

## Lizenz

Jeder darf Zeichenkino kostenlos nutzen, verändern und weitergeben, auch kommerziell. **Bedingung:** Wer die App,
eine veränderte Version oder wesentliche Teile des Codes veröffentlicht, muss gut sichtbar auf
<https://github.com/AxolotLP/zeichenkino> verlinken. Für Bilder und Videos, die du mit der App erstellst, gilt das nicht.
Verbindlich ist der Text in [LICENSE](LICENSE).

Das AppImage enthält FFmpeg (GPL 3 oder später), Qt und weitere freie Software unter eigenen Lizenzen,
siehe [THIRD_PARTY.md](THIRD_PARTY.md).
