# Avell ION A70i RGB Control

Native Windows utility for the Avell ION A70i by Renato Andrade. The application uses Rust and Slint to control the front RGB light bar and single-zone keyboard independently.

- Solid colors, front bar effects, English-named presets, brightness and speed controls.
- Brazilian Portuguese and English with Portuguese as the default.
- Optional keyboard backlight timeout after 15, 30 or 60 seconds of system inactivity. Activity restores the selected color while the application is running.
- Windows Acrylic backdrop with a dark tint, vector icons and Plus Jakarta Sans.

## Build

Install Rust 1.93 or later, the MSVC toolchain and the Windows SDK. From the repository root run:

    cargo build --release --manifest-path native/Cargo.toml
    cargo test --release --manifest-path native/Cargo.toml

The executable is native/target/release/avell-native.exe. Launch it normally for hardware control, or pass --preview to disable hardware writes and preference persistence.

The app stores lighting and application preferences in %LOCALAPPDATA%\Avell A70i RGB Control. Keyboard control requires the existing Avell ACPI driver. Keep Avell's system drivers and services installed. To avoid conflicting light commands, use only one RGB control application at a time.

The ignored tests in the hardware modules require an attached Avell laptop and should be run deliberately.

## Assets

The app uses Lucide SVG icons under the [ISC license](icons/LICENSE) and embedded Plus Jakarta Sans weights 400, 600 and 700 under the [SIL Open Font License](fonts/LICENSE).
