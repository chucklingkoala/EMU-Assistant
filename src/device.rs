//! What kind of machine this is, for the handheld screen: the size of its screen, touch,
//! and the battery.

use crate::config::HandheldStart;

/// Screens up to this diagonal belong to a handheld.
const HANDHELD_INCHES: f64 = 10.0;
/// Below this charge a copy may not get to its end.
const LOW_BATTERY: u8 = 20;

/// What decides whether the handheld screen opens at the start.
#[derive(Clone, Copy, Debug, Default)]
pub struct Start {
    /// `--handheld` was given.
    pub asked: bool,
    /// Started from a drive that holds a package.
    pub on_drive: bool,
    /// The package was deployed to this machine before.
    pub known: bool,
    /// The package comes from this machine.
    pub source: bool,
    /// This looks like a handheld.
    pub handheld: bool,
}

impl Start {
    pub fn opens(self, setting: HandheldStart) -> bool {
        self.asked
            || match setting {
                HandheldStart::Automatic => self.on_drive && self.known && !self.source && self.handheld,
                HandheldStart::Always => self.on_drive && !self.source,
                HandheldStart::Never => false,
            }
    }
}

/// A small screen, or a touch screen with a gamepad for when Windows doesn't know the
/// screen's size.
pub fn is_handheld(gamepad: impl FnOnce() -> bool) -> bool {
    imp::screen_inches().is_some_and(|d| d <= HANDHELD_INCHES) || (imp::touch() && gamepad())
}

/// The charge in percent when it is low and the machine isn't plugged in.
pub fn low_battery() -> Option<u8> {
    imp::on_battery().filter(|p| *p < LOW_BATTERY)
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, HORZSIZE, VERTSIZE};
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_MAXIMUMTOUCHES};

    /// The diagonal of the main screen.
    pub fn screen_inches() -> Option<f64> {
        let (w, h) = unsafe {
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let size = (GetDeviceCaps(dc, HORZSIZE as i32), GetDeviceCaps(dc, VERTSIZE as i32));
            ReleaseDC(std::ptr::null_mut(), dc);
            size
        };
        (w > 0 && h > 0).then(|| f64::from(w).hypot(f64::from(h)) / 25.4)
    }

    /// A real touch screen; some other devices count as one finger.
    pub fn touch() -> bool {
        unsafe { GetSystemMetrics(SM_MAXIMUMTOUCHES) > 1 }
    }

    /// The charge in percent, when running on the battery.
    pub fn on_battery() -> Option<u8> {
        unsafe {
            let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
            (GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0 && s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn screen_inches() -> Option<f64> {
        None
    }
    pub fn touch() -> bool {
        false
    }
    pub fn on_battery() -> Option<u8> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_the_handheld_screen_opens() {
        use HandheldStart::*;
        let ready = Start { on_drive: true, known: true, handheld: true, ..Default::default() };
        assert!(ready.opens(Automatic));
        for not in [
            Start { on_drive: false, ..ready },
            Start { known: false, ..ready },
            Start { handheld: false, ..ready },
            Start { source: true, ..ready },
        ] {
            assert!(!not.opens(Automatic), "{not:?}");
        }
        assert!(Start { on_drive: true, ..Default::default() }.opens(Always));
        assert!(!Start { on_drive: true, source: true, ..Default::default() }.opens(Always), "the PC the drive comes from");
        assert!(!ready.opens(Never));
        assert!(Start { asked: true, ..Default::default() }.opens(Never), "--handheld wins");
    }

    #[test]
    fn asking_windows_works() {
        is_handheld(|| false);
        low_battery();
    }
}
