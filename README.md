# Avell ION A70i RGB Control

Native Windows utility for the Avell ION A70i by Renato Andrade. The application uses Rust and Slint to control the front RGB light bar and single-zone keyboard independently.

- Solid colors, front bar effects, English-named presets, brightness and speed controls.
- Brazilian Portuguese and English with Portuguese as the default.
- Optional keyboard backlight timeout after 15, 30 or 60 seconds of system inactivity. Activity restores the selected color while the application is running.
- Windows Acrylic backdrop with a dark tint, vector icons and Plus Jakarta Sans.

## Download

[Download v0.1.0 for Windows x64 (ZIP)](https://drive.google.com/file/d/1J1qZGqUVzcIKlBczjUnZh3daS6YvCirt/view?usp=sharing)

Extract the ZIP, then run `Avell ION A70i RGB Control.exe`. The archive includes a quick-start guide and the matching source snapshot.

## Screenshot

<img src="docs/keyboard-control.png" width="430" alt="Keyboard lighting controls with the ABNT2 keyboard preview and color picker">

## Build from source on Windows

1. Install [Git for Windows](https://git-scm.com/download/win).
2. Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with the **Desktop development with C++** workload. Include the MSVC x64 build tools and a Windows SDK.
3. Install [Rust via rustup](https://rustup.rs/) with the Windows MSVC toolchain. Rust 1.93 or later is required.
4. Open PowerShell, clone the repository, and build.

```powershell
git clone https://github.com/codezerostd-rgb/avell-a70i-rgb-control.git
Set-Location avell-a70i-rgb-control
cargo build --release --locked
```

Run `.\target\release\avell-native.exe` for normal hardware control. To try the UI without writing to the hardware or saving preferences, run:

```powershell
.\target\release\avell-native.exe --preview
```

The app stores lighting and application preferences in %LOCALAPPDATA%\Avell A70i RGB Control. Keyboard control requires the existing Avell ACPI driver. Keep Avell's system drivers and services installed. To avoid conflicting light commands, use only one RGB control application at a time.

The ignored tests in the hardware modules require an attached Avell laptop and should be run deliberately.

## Development checks

```powershell
cargo fmt --all --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

The Windows CI workflow runs these checks and builds the release executable for pushes to `main` and pull requests. The hardware-dependent tests remain opt-in.

## License

Copyright © 2026 Renato Andrade. The application source is licensed under [GPL-3.0-only](LICENSE). Bundled fonts and icons retain their own licenses.

## Assets

The app uses Lucide SVG icons under the [ISC license](icons/LICENSE) and embedded Plus Jakarta Sans weights 400, 600 and 700 under the [SIL Open Font License](fonts/LICENSE).
