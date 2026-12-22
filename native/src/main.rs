#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bar;
mod graphics;
mod keyboard;
mod keyboard_preview;
use slint::{ComponentHandle, Model};
slint::slint! {export {Controller, Locale} from "ui.slint";}
use bar::{Bar, Lighting, Mode};
use graphics::{hsv, rgb};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
struct AppPreferences {
    portuguese: bool,
    keyboard_timeout: u32,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            portuguese: true,
            keyboard_timeout: 0,
        }
    }
}

fn save_json(path: &Path, value: &impl Serialize) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, path)
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Preferences {
    #[serde(default)]
    presets: [u8; 5],
    power: bool,
    mode: i32,
    effect: i32,
    brightness: i32,
    speed: i32,
    hue: f32,
    sat: f32,
    val: f32,
}
impl Preferences {
    fn read(ui: &Controller) -> Self {
        Self {
            presets: std::array::from_fn(|i| ui.get_presets().row_data(i).unwrap_or(0) as u8),
            power: ui.get_power(),
            mode: ui.get_mode(),
            effect: ui.get_effect(),
            brightness: ui.get_brightness(),
            speed: ui.get_speed(),
            hue: ui.get_hue(),
            sat: ui.get_sat(),
            val: ui.get_val(),
        }
    }
    fn valid(&self) -> bool {
        (1..=6).contains(&self.mode)
            && (2..=6).contains(&self.effect)
            && (0..=100).contains(&self.brightness)
            && (1..=10).contains(&self.speed)
            && (0.0..=360.0).contains(&self.hue)
            && [self.sat, self.val].iter().all(|v| (0.0..=1.0).contains(v))
    }
    fn show(self, ui: &Controller) {
        ui.set_presets(slint::ModelRc::new(slint::VecModel::from(
            self.presets.map(i32::from).to_vec(),
        )));
        ui.set_power(self.power);
        ui.set_mode(self.mode);
        ui.set_effect(self.effect);
        ui.set_brightness(self.brightness);
        ui.set_speed(self.speed);
        ui.set_hue(self.hue);
        ui.set_sat(self.sat);
        ui.set_val(self.val);
    }
    fn lighting(self) -> Lighting {
        let mode = match self.mode {
            2 => Mode::Breathing,
            3 => Mode::Wave,
            4 => Mode::Marquee,
            5 => Mode::Neon,
            6 => Mode::Runner,
            _ => Mode::Solid,
        };
        Lighting {
            preset: self
                .presets
                .get((self.mode - 2) as usize)
                .copied()
                .unwrap_or(0),
            enabled: self.power,
            mode,
            rgb: rgb(self.hue, self.sat, self.val),
            speed: self.speed as u8,
            brightness: self.brightness as u8,
        }
    }
}

enum Command {
    Apply(Preferences),
    Timeout(u32),
}

fn write_loop(
    rx: mpsc::Receiver<Command>,
    ui: slint::Weak<Controller>,
    path: PathBuf,
    keyboard: bool,
    mut state: Preferences,
    mut timeout: u32,
) {
    let mut bar = Bar::default();
    let mut fn_level = None;
    let mut pending_save = false;
    let mut asleep = false;
    let mut retry_at = Instant::now();
    loop {
        let message =
            if pending_save || (timeout > 0 && state.power && state.brightness > 0) || asleep {
                rx.recv_timeout(Duration::from_millis(400))
            } else {
                rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            };
        let mut changed = false;
        match message {
            Ok(first) => {
                // Drain queued drags while preserving independent timeout changes.
                for command in std::iter::once(first).chain(rx.try_iter()) {
                    match command {
                        Command::Apply(next) => {
                            state = next;
                            changed = true;
                            pending_save = true;
                        }
                        Command::Timeout(seconds) => timeout = seconds,
                    }
                }
            }
            Err(e) => {
                if pending_save {
                    pending_save = false;
                    if let Err(error) = save_json(&path, &state) {
                        eprintln!("{error}");
                        let _ = ui.upgrade_in_event_loop(|view| {
                            view.set_failure("Could not save preferences".into())
                        });
                    }
                }
                if e == mpsc::RecvTimeoutError::Disconnected {
                    // Restore the user's selected lighting when the app stops
                    // monitoring inactivity.
                    if asleep {
                        let data = state.lighting();
                        let _ =
                            keyboard::apply(data.rgb, data.brightness, data.enabled, &mut fn_level);
                    }
                    break;
                }
            }
        }
        let sleep = keyboard
            && timeout > 0
            && state.power
            && state.brightness > 0
            && keyboard::idle_seconds().is_some_and(|seconds| seconds >= timeout);
        if changed || (sleep != asleep && Instant::now() >= retry_at) {
            let data = state.lighting();
            let result = if keyboard {
                keyboard::apply(
                    data.rgb,
                    data.brightness,
                    data.enabled && !sleep,
                    &mut fn_level,
                )
            } else {
                bar.apply(data)
            };
            if result.is_ok() {
                asleep = sleep;
            } else {
                // Avoid repeatedly opening or writing an unavailable controller.
                retry_at = Instant::now() + Duration::from_secs(2);
            }
            let err = result
                .err()
                .filter(|err| !keyboard || err != keyboard::BUSY)
                .unwrap_or_default();
            let _ = ui.upgrade_in_event_loop(move |view| {
                if keyboard {
                    view.set_keyboard_idle(asleep);
                }
                if view.get_keyboard() == keyboard && (changed || !err.is_empty()) {
                    view.set_failure(err.into());
                }
            });
            if changed {
                thread::sleep(Duration::from_millis(if keyboard { 80 } else { 40 }));
            }
        }
    }
}

fn style_window(ui: &Controller) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::*;
    let handle = ui.window().window_handle();
    let Ok(window) = handle.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(raw) = window.as_raw() {
        let hwnd = raw.hwnd.get() as _;
        // SAFETY: these DWM attributes take a single 32-bit value. The borrowed
        // window handle and the value remain valid throughout each call.
        let set = |attribute: i32, value: i32| unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute as _,
                std::ptr::from_ref(&value).cast(),
                size_of_val(&value) as u32,
            ) >= 0
        };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        ui.set_glass(set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW));
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let preview = std::env::args().any(|a| a == "--preview");
    let ui = Controller::new()?;
    let defaults = Preferences::read(&ui);
    // Preserve the original preference directory across the display-name change.
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LocalAppData")?)
        .join("Avell A70i RGB Control")
        .join("settings.json");
    let keyboard_path = path.with_file_name("keyboard.json");
    let app_path = path.with_file_name("app.json");
    let options: AppPreferences = if preview {
        None
    } else {
        fs::read(&app_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
    }
    .unwrap_or_default();
    let timeout = if [0, 15, 30, 60].contains(&options.keyboard_timeout) {
        options.keyboard_timeout
    } else {
        0
    };
    ui.global::<Locale>().set_portuguese(options.portuguese);
    ui.set_keyboard_timeout(timeout as i32);
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    let load = |file: &std::path::Path| {
        fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
            .filter(Preferences::valid)
            .filter(|_| !preview)
    };
    let front = load(&path).unwrap_or(defaults);
    let keys = load(&keyboard_path)
        .filter(|p| p.mode == 1)
        .unwrap_or(Preferences {
            brightness: 100,
            ..defaults
        });
    front.show(&ui);
    let devices = [Cell::new(front), Cell::new(keys)];
    let view = ui.as_weak();
    ui.on_switch_device(move |keyboard| {
        let ui = view.unwrap();
        if ui.get_keyboard() == keyboard {
            return;
        }
        devices[ui.get_keyboard() as usize].set(Preferences::read(&ui));
        ui.set_keyboard(keyboard);
        ui.set_failure("".into());
        ui.set_copied(false);
        devices[keyboard as usize].get().show(&ui);
    });
    ui.set_preview(preview);
    ui.on_wheel(graphics::wheel);
    ui.on_color_square(graphics::color_square);
    ui.on_keyboard_preview(keyboard_preview::render);
    ui.on_beam(graphics::beam);
    ui.on_rgb_color(|h, s, v| {
        let [r, g, b] = rgb(h, s, v);
        slint::Color::from_rgb_u8(r, g, b)
    });
    ui.on_format_color(|c| format!("#{:02X}{:02X}{:02X}", c.red(), c.green(), c.blue()).into());
    let (tx, rx) = mpsc::channel();
    let view = ui.as_weak();
    let worker = thread::spawn(move || write_loop(rx, view, path, false, front, 0));
    let (key_tx, key_rx) = mpsc::channel();
    let view = ui.as_weak();
    let keyboard_worker = thread::spawn(move || {
        write_loop(
            key_rx,
            view,
            keyboard_path,
            true,
            keys,
            if preview { 0 } else { timeout },
        )
    });
    let settings_tx = key_tx.clone();
    let view = ui.as_weak();
    ui.on_settings_changed(move || {
        let ui = view.unwrap();
        if !preview {
            let options = AppPreferences {
                portuguese: ui.global::<Locale>().get_portuguese(),
                keyboard_timeout: ui.get_keyboard_timeout() as u32,
            };
            let _ = settings_tx.send(Command::Timeout(options.keyboard_timeout));
            if let Err(error) = save_json(&app_path, &options) {
                eprintln!("{error}");
                ui.set_failure("Could not save preferences".into());
            }
        }
    });
    let view = ui.as_weak();
    ui.on_apply(move || {
        let ui = view.unwrap();
        if !preview {
            let output = if ui.get_keyboard() { &key_tx } else { &tx };
            let _ = output.send(Command::Apply(Preferences::read(&ui)));
        }
    });
    let view = ui.as_weak();
    ui.on_set_hex(move |code| {
        if let Some([h, s, v]) = hsv(&code) {
            let ui = view.unwrap();
            ui.set_hue(h);
            ui.set_sat(s);
            ui.set_val(v);
            ui.invoke_apply();
        }
    });
    let view = ui.as_weak();
    ui.on_copy(move || {
        let ui = view.unwrap();
        let [r, g, b] = rgb(ui.get_hue(), ui.get_sat(), ui.get_val());
        if arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(format!("#{r:02X}{g:02X}{b:02X}")))
            .is_ok()
        {
            ui.set_copied(true);
            let weak = ui.as_weak();
            slint::Timer::single_shot(Duration::from_secs(1), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_copied(false)
                }
            });
        }
    });
    let view = ui.as_weak();
    ui.on_drag(move |x, y| {
        let ui = view.unwrap();
        let win = ui.window();
        let mut pos = win.position();
        pos.x += (x * win.scale_factor()).round() as i32;
        pos.y += (y * win.scale_factor()).round() as i32;
        win.set_position(pos);
    });
    let view = ui.as_weak();
    ui.on_minimize(move || view.unwrap().window().set_minimized(true));
    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    ui.show()?;
    // Wait for Winit's initial window setup, which resets early DWM attributes.
    let view = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        if let Some(ui) = view.upgrade() {
            style_window(&ui);
        }
    });
    let result = slint::run_event_loop();
    ui.on_apply(|| {});
    ui.on_settings_changed(|| {});
    worker.join().map_err(|_| "Lighting worker stopped")?;
    keyboard_worker
        .join()
        .map_err(|_| "Keyboard worker stopped")?;
    result?;
    Ok(())
}
