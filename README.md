# Asciimera

Turns images into ASCII images and videos into ASCII videos. Runs on Linux (x86_64) as a single AppImage file.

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

Get the AppImage from [Releases](https://github.com/AxolotLP/Asciimera/releases/latest), make it executable and start it:

```sh
chmod +x Asciimera-x86_64.AppImage
./Asciimera-x86_64.AppImage
```

The button "Add to app menu" creates a menu entry, so the app also gets its icon in the task bar.

## Building

Asciimera is written in Rust. It calls the bundled FFmpeg to read and write videos.

```sh
./build.sh
./Asciimera-x86_64.AppImage
```

The script downloads Rust, Zig and FFmpeg into `build/` and installs nothing on your system. It needs `bash`, `curl`,
`python3`, `desktop-file-validate` and a C compiler. For development, `cargo run` and `cargo test` are enough,
with `ffmpeg` installed.

### Translations

Every language is a text file in [`lang/`](lang). Corrections by native speakers are welcome.
To add a language, copy `lang/en.txt`, translate it and list it in `src/lang.rs`.

## Command line

```sh
./Asciimera-x86_64.AppImage movie.mp4 movie_ascii.mp4 --columns 200 --color 00ff5a
./Asciimera-x86_64.AppImage --help
```

## License

Everyone may use, modify and share Asciimera for free, including commercially. **Condition:** anyone who publishes the
app, a modified version or substantial parts of the code must include a clearly visible link to
<https://github.com/AxolotLP/Asciimera>. This does not apply to images and videos you create with the app.
The text in [LICENSE](LICENSE) is binding.

The AppImage contains FFmpeg (GPL 3 or later) and other free software under their own licenses,
see [THIRD_PARTY.md](THIRD_PARTY.md).
