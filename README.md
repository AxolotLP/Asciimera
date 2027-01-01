# Asciimera

> This branch contains only the code for Windows. It is made from the branch `main` with `packaging/only.py`.

Turns images into ASCII images and videos into ASCII videos. Runs on Linux, Windows and macOS.

![Asciimera showing a sunset as a colored ASCII video](docs/screenshot.png)

## Features

- Save images (PNG, JPG, WebP and more) as PNG, JPG, WebP or a text file
- Save videos (MP4, MKV, WebM, MOV and more) and animated GIFs as MP4 with the original sound or as GIF
- Watch the ASCII video with sound inside the app before exporting it
- 40 to 400 characters per line, several character sets or your own characters
- Original colors, black and white, Matrix green, amber or a custom color
- Interface in 20 languages: English, Bulgarian, Czech, Danish, Dutch, Finnish, French, German, Greek, Hungarian,
  Italian, Norwegian, Polish, Portuguese, Romanian, Russian, Spanish, Swedish, Turkish and Ukrainian

## Download

Get the file for your system from [Releases](https://github.com/AxolotLP/Asciimera/releases/latest):

| System | File |
|---|---|
| Linux (x86_64) | `Asciimera-x86_64.AppImage` |
| Windows 10 and 11 (x86_64) | `Asciimera-Windows-x86_64-Setup.exe` |
| macOS 12 or newer (Apple Silicon) | `Asciimera-macOS-arm64.dmg` |

**Linux:** Make the file executable and start it. The button "Add to app menu" creates a menu entry, so the app also
gets its icon in the task bar.

```sh
chmod +x Asciimera-x86_64.AppImage
./Asciimera-x86_64.AppImage
```

**Windows:** Run the installer, it does not need administrator rights. The app is not signed with a paid certificate,
so Windows may show a warning. Click "More info" and then "Run anyway".

**macOS:** Open the file and drag Asciimera into the Applications folder. The app is not signed with a paid Apple account,
so macOS blocks it at first. Try to open it once, then go to System Settings → Privacy & Security and click
"Open Anyway".

## Building

Asciimera is written in Rust. It calls the bundled FFmpeg to read and write videos.

```sh
./build.sh
./Asciimera-x86_64.AppImage
```

The script downloads Rust, Zig and FFmpeg into `build/` and installs nothing on your system. It needs `bash`, `curl`,
`python3`, `desktop-file-validate` and a C compiler. For development, `cargo run` and `cargo test` are enough,
with `ffmpeg` installed.

The Windows version is built with `build-windows.ps1`, the macOS version with `build-macos.sh`, each on that system.

The branch `main` contains the code for all systems. These branches contain only the code for one of them:
[`build/linux`](https://github.com/AxolotLP/Asciimera/tree/build/linux), [`build/windows`](https://github.com/AxolotLP/Asciimera/tree/build/windows) and [`build/macos`](https://github.com/AxolotLP/Asciimera/tree/build/macos).
They are made from `main` with `packaging/only.py`.

### Translations

Every language is a text file in [`lang/`](lang). Corrections by native speakers are welcome.
To add a language, copy `lang/en.txt`, translate it and list it in `src/lang.rs`.

## Command line

```sh
./Asciimera-x86_64.AppImage movie.mp4 movie_ascii.mp4 --columns 200 --color 00ff5a
./Asciimera-x86_64.AppImage --help
```

On Windows the program is `%LOCALAPPDATA%\Programs\Asciimera\asciimera.exe`, on macOS
`/Applications/Asciimera.app/Contents/MacOS/asciimera`.

## License

Everyone may use, modify and share Asciimera for free, including commercially. **Condition:** anyone who publishes the
app, a modified version or substantial parts of the code must include a clearly visible link to
<https://github.com/AxolotLP/Asciimera>. This does not apply to images and videos you create with the app.
The text in [LICENSE](LICENSE) is binding.

The downloads contain FFmpeg (GPL 3 or later) and other free software under their own licenses,
see [THIRD_PARTY.md](THIRD_PARTY.md).
