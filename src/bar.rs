use hidapi::{HidApi, HidDevice};

#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Mode {
    Solid = 1,
    Breathing,
    Wave,
    Marquee,
    Neon,
    Runner,
}

pub struct Lighting {
    pub(crate) preset: u8,
    pub(crate) enabled: bool,
    pub(crate) mode: Mode,
    pub(crate) rgb: [u8; 3],
    pub(crate) brightness: u8,
    pub(crate) speed: u8,
}

// Windows HID reserves byte zero for the report number on this interface.
type Report = [u8; 9];

pub(crate) fn colors(preset: u8) -> [[u8; 3]; 7] {
    let hex = match preset {
        1 => [
            0x00ffd0, 0x00dfff, 0x009bff, 0x3155ff, 0x703aff, 0xa635ff, 0xdc38ff,
        ],
        2 => [
            0xffcf38, 0xff9326, 0xff6018, 0xff3045, 0xff146f, 0xef169d, 0xac20ce,
        ],
        3 => [
            0x82ff63, 0x20ff98, 0x03f6bb, 0x00e6d7, 0x00bcee, 0x008bfa, 0x174af8,
        ],
        _ => [
            0xff0000, 0xff6400, 0xffdc00, 0x00ff28, 0x00ffff, 0x003cff, 0xb400ff,
        ],
    };
    hex.map(|n: u32| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
impl Lighting {
    fn reports(&self) -> Result<Vec<Report>, String> {
        if self.brightness > 100 || !(1..=10).contains(&self.speed) {
            return Err("Invalid brightness or speed".into());
        }
        let on = self.enabled && self.brightness > 0;
        let mode = if on { self.mode } else { Mode::Solid };
        let mut reports = Vec::with_capacity(8);
        let mut slot = |index, rgb: [u8; 3]| {
            let [r, g, b] = rgb;
            reports.push([0, 0x14, 0, index, r, g, b, 0, 0])
        };
        let palette = match mode {
            Mode::Solid => {
                slot(1, if on { self.rgb } else { [0; 3] });
                1
            }
            // Wave uses its own fixed rainbow. Other animations use seven slots.
            Mode::Wave => 8,
            _ => {
                for (i, color) in colors(self.preset).into_iter().enumerate() {
                    slot(i as u8 + 1, color);
                }
                8
            }
        };
        reports.push([
            0,
            8,
            0x22,
            mode as u8,
            11 - self.speed,
            if on { self.brightness } else { 0 },
            palette,
            1,
            0,
        ]);
        Ok(reports)
    }
}

fn open() -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let mut devices = api.device_list().filter(|d| {
        d.vendor_id() == 0x048d
            && d.product_id() == 0x7001
            && d.usage_page() == 0xff03
            && d.usage() == 2
            && d.path()
                .to_string_lossy()
                .to_ascii_lowercase()
                .split('#')
                .nth(1)
                == Some("vid_048d&pid_7001&mi_01")
    });
    let target = devices.next().ok_or("Front light bar not detected")?;
    if devices.next().is_some() {
        return Err("Multiple matching bars detected".into());
    }
    target
        .open_device(&api)
        .map_err(|e| format!("Cannot open light bar: {e}"))
}

#[derive(Default)]
pub struct Bar(Option<HidDevice>);

impl Bar {
    pub fn apply(&mut self, lighting: Lighting) -> Result<(), String> {
        let reports = lighting.reports()?;
        let handle = match self.0.as_ref() {
            Some(h) => h,
            None => self.0.insert(open()?),
        };
        for report in reports {
            if let Err(e) = handle.send_feature_report(&report) {
                self.0 = None;
                return Err(format!("Light bar write failed: {e}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cyan() -> Lighting {
        Lighting {
            preset: 0,
            enabled: true,
            mode: Mode::Solid,
            rgb: [0, 255, 255],
            brightness: 75,
            speed: 8,
        }
    }
    #[test]
    fn matches_verified_hardware_sequence() {
        let mut l = cyan();
        assert_eq!(
            l.reports().unwrap(),
            [
                [0, 20, 0, 1, 0, 255, 255, 0, 0],
                [0, 8, 34, 1, 3, 75, 1, 1, 0]
            ]
        );
        l.mode = Mode::Wave;
        assert_eq!(l.reports().unwrap(), [[0, 8, 34, 3, 3, 75, 8, 1, 0]]);
    }
    #[test]
    fn off_and_limits() {
        let mut l = cyan();
        l.enabled = false;
        assert_eq!(
            l.reports().unwrap(),
            [[0, 20, 0, 1, 0, 0, 0, 0, 0], [0, 8, 34, 1, 3, 0, 1, 1, 0]]
        );
        l.speed = 0;
        assert!(l.reports().is_err());
        l.speed = 11;
        assert!(l.reports().is_err());
        l.speed = 8;
        l.brightness = 101;
        assert!(l.reports().is_err());
    }
    #[test]
    fn presets_only_affect_palette_modes() {
        let mut l = cyan();
        for mode in [
            Mode::Solid,
            Mode::Wave,
            Mode::Breathing,
            Mode::Marquee,
            Mode::Neon,
            Mode::Runner,
        ] {
            l.mode = mode;
            l.preset = 0;
            let default = l.reports().unwrap();
            for p in 1..=3 {
                l.preset = p;
                let reports = l.reports().unwrap();
                if matches!(mode, Mode::Solid | Mode::Wave) {
                    assert_eq!(reports, default);
                } else {
                    assert_ne!(reports, default);
                    assert_eq!(reports.last(), default.last());
                    for (r, c) in reports.iter().zip(colors(p)) {
                        assert_eq!(r[4..7], c);
                    }
                }
            }
        }
    }
    #[test]
    fn full_palette() {
        let mut l = cyan();
        l.mode = Mode::Runner;
        let r = l.reports().unwrap();
        assert_eq!(r.len(), 8);
        assert_eq!(r[6][3], 7);
        assert_eq!(r[7][3], 6);
    }
    #[test]
    #[ignore = "Requires an attached Avell front bar, opens without sending reports"]
    fn open_attached_bar() {
        open().unwrap();
    }
}
