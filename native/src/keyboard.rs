//! A70i single-zone lighting only. The Fn key enables host control.
//! Never change platform mode, fan settings or saved firmware defaults.
use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    thread,
    time::Duration,
};
use windows_sys::Win32::System::{
    IO::DeviceIoControl,
    Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
};

#[repr(u32)]
#[derive(Copy, Clone)]
enum Register {
    Support = 0x766,
    Apply = 0x767,
    Red = 0x769,
    Green = 0x76a,
    Blue = 0x76b,
    Level = 0x78c,
}
const RGB: [Register; 3] = [Register::Red, Register::Green, Register::Blue];
const READ: u32 = 0x9C40A488;
const WRITE: u32 = 0x9C40A48C;
const MAX: u8 = 50;
pub const BUSY: &str = "Keyboard controller busy";

/// System input inactivity (keyboard or mouse), in seconds.
pub fn idle_seconds() -> Option<u32> {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the initialized structure is the exact size required by User32.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // Both values are 32-bit Windows tick counts and wrap at the same boundary.
    Some(unsafe { GetTickCount() }.wrapping_sub(info.dwTime) / 1000)
}

fn is_a70i() -> bool {
    let mut out = [0u16; 64];
    let mut size = size_of_val(&out) as u32;
    // SAFETY: fixed null-terminated strings, writable UTF-16 buffer with its byte length.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows_sys::w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            windows_sys::w!("BaseBoardProduct"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            out.as_mut_ptr().cast(),
            &mut size,
        )
    };
    rc == 0
        && String::from_utf16_lossy(&out)
            .trim_end_matches('\0')
            .trim()
            .eq_ignore_ascii_case("ION A70i")
}

fn levels(rgb: [u8; 3], brightness: u8, power: bool) -> [u8; 3] {
    if !power {
        return [0; 3];
    }
    rgb.map(|c| ((c as u32 * brightness.min(100) as u32 * MAX as u32 + 12750) / 25500) as u8)
}

struct Keyboard(File);
impl Keyboard {
    fn open() -> Result<Self, String> {
        if !is_a70i() {
            return Err("Keyboard control requires an Avell ION A70i.".into());
        }
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(3)
            .open(r"\\.\ACPIDriver")
            .map_err(|e| format!("Avell ACPI driver unavailable: {e}"))?;
        Ok(Self(f))
    }
    fn request(&self, reg: Register, write: Option<u8>) -> Result<u8, String> {
        if let Some(n) = write {
            match reg {
                Register::Red | Register::Green | Register::Blue if n <= MAX => (),
                Register::Apply if n == 0x20 => (),
                Register::Level if n >> 5 <= 4 && n & 0x12 == 0x10 => (),
                _ => return Err("Invalid keyboard operation".into()),
            }
        }
        let input = [reg as u32, write.unwrap_or_default() as u32];
        let mut output = 0u32;
        let mut count = 0;
        let (op, len) = if write.is_some() {
            (WRITE, 8)
        } else {
            (READ, 4)
        };
        // SAFETY: synchronous driver call. All buffers and the handle remain alive until return.
        let ok = unsafe {
            DeviceIoControl(
                self.0.as_raw_handle(),
                op,
                input.as_ptr().cast(),
                len,
                std::ptr::from_mut(&mut output).cast(),
                4,
                &mut count,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(format!("Keyboard I/O: {}", std::io::Error::last_os_error()));
        }
        if write.is_some() {
            return Ok(0);
        }
        if count != 4 || output > 255 {
            return Err("Unexpected Avell driver response".into());
        }
        Ok(output as u8)
    }
    fn read(&self, reg: Register) -> Result<u8, String> {
        self.request(reg, None)
    }
    fn colors(&self) -> Result<[u8; 3], String> {
        let c = [self.read(RGB[0])?, self.read(RGB[1])?, self.read(RGB[2])?];
        if c.iter().any(|v| *v > MAX) {
            return Err("Unknown keyboard color range".into());
        }
        Ok(c)
    }
    fn ready(&self) -> Result<(), String> {
        let support = self.read(Register::Support)?;
        let level = self.read(Register::Level)?;
        if support & 4 == 0 || level >> 5 > 4 {
            return Err("Single-zone RGB unavailable".into());
        }
        if support & 0x20 == 0 {
            return Err("Raise keyboard brightness with Fn, then retry.".into());
        }
        Ok(())
    }
    fn level(&self, level: u8) -> Result<(), String> {
        let status = self.read(Register::Level)?;
        if status >> 5 > 4 || level > 4 {
            return Err("Invalid keyboard level".into());
        }
        // Preserve controller-owned flags and clear the sleep bit on a user action.
        self.request(Register::Level, Some((status & 0x0d) | (level << 5) | 0x10))?;
        thread::sleep(Duration::from_millis(35));
        if self.read(Register::Level)? >> 5 != level {
            return Err("Keyboard brightness did not change".into());
        }
        Ok(())
    }
    fn idle(&self) -> Result<(), String> {
        for delay in [8, 8, 8, 8, 16, 32, 64, 96] {
            // Avell leaves its keyboard welcome flag (0x80) set at idle.
            // Do not replay it or any unrelated one-shot requests.
            if matches!(self.read(Register::Apply)?, 0 | 0x80) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(delay));
        }
        Err(BUSY.into())
    }
    fn set(&self, desired: [u8; 3], saved: &mut Option<u8>) -> Result<(), String> {
        self.ready()?;
        self.idle()?;
        let status = self.read(Register::Level)?;
        if status >> 5 > 0 {
            *saved = Some(status >> 5)
        }
        if desired == [0; 3] {
            if status >> 5 == 0 {
                return Ok(());
            }
            return self.level(0);
        }
        if status >> 5 == 0 || status & 2 != 0 {
            self.level(saved.unwrap_or(3))?;
        }
        let original = self.colors()?;
        for (i, channel) in RGB.into_iter().enumerate() {
            if original[i] != desired[i] {
                if let Err(e) = self.request(channel, Some(desired[i])) {
                    for j in 0..i {
                        if original[j] != desired[j] {
                            let _ = self.request(RGB[j], Some(original[j]));
                        }
                    }
                    return Err(e);
                }
            }
        }
        self.idle()?;
        self.request(Register::Apply, Some(0x20))?;
        thread::sleep(Duration::from_millis(20));
        if self.colors()? != desired {
            return Err("Keyboard color overridden. Check Avell Custom Control.".into());
        }
        Ok(())
    }
}
pub fn apply(
    rgb: [u8; 3],
    brightness: u8,
    power: bool,
    saved: &mut Option<u8>,
) -> Result<(), String> {
    Keyboard::open()?.set(levels(rgb, brightness, power), saved)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Opt-in temporary keyboard color test"]
    fn temporary_color() {
        if std::env::var("AVELL_TEST_COLOR").as_deref() != Ok("yes") {
            return;
        }
        let kb = Keyboard::open().unwrap();
        kb.ready().unwrap();
        kb.idle().unwrap();
        let original = kb.colors().unwrap();
        assert_ne!(original, [0; 3], "Wait for a stable starting color");
        let mut saved = None;
        let test = kb.set([35, 0, 35], &mut saved);
        thread::sleep(Duration::from_secs(4));
        let during = kb.colors();
        let off = kb.set([0; 3], &mut saved);
        let level = kb.read(Register::Level);
        let restore = kb.set(original, &mut saved);
        println!(
            "Before {original:?}, during {during:?}, after {:?}",
            kb.colors()
        );
        restore.unwrap();
        off.unwrap();
        assert_eq!(level.unwrap() >> 5, 0);
        test.unwrap();
        assert_eq!(during.unwrap(), [35, 0, 35]);
    }
    #[test]
    fn scales_without_changing_fn_level() {
        assert_eq!(levels([0, 255, 255], 100, true), [0, 50, 50]);
        assert_eq!(levels([255, 0, 128], 50, true), [25, 0, 13]);
        assert_eq!(levels([255; 3], 100, false), [0; 3]);
    }
    #[test]
    #[ignore = "Read-only check on an attached A70i"]
    fn inspect_keyboard() {
        let kb = Keyboard::open().unwrap();
        println!(
            "Current channels {:?}, level {}, support {:x}, trigger {:x}",
            kb.colors().unwrap(),
            kb.read(Register::Level).unwrap() >> 5,
            kb.read(Register::Support).unwrap(),
            kb.read(Register::Apply).unwrap()
        );
        kb.ready().unwrap();
    }
}
