//! Gamepads for the handheld screen, read through XInput. Handhelds present their own
//! controls as an Xbox controller.

use std::time::{Duration, Instant};

/// What a button does on the handheld screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    /// A
    Accept,
    /// B
    Back,
    /// X
    Details,
    /// Y
    Full,
    /// LB and RB
    PageUp,
    PageDown,
}

/// XInput's button bits (the first four are the D-pad).
const BUTTONS: [(u16, Press); 10] = [
    (0x0001, Press::Up),
    (0x0002, Press::Down),
    (0x0004, Press::Left),
    (0x0008, Press::Right),
    (0x1000, Press::Accept),
    (0x2000, Press::Back),
    (0x4000, Press::Details),
    (0x8000, Press::Full),
    (0x0100, Press::PageUp),
    (0x0200, Press::PageDown),
];
/// The buttons that repeat while they are held.
const DIRECTIONS: u16 = 0x030F;
/// How far the stick has to go to count as a direction (of 32767).
const STICK: i32 = 16_000;
/// A held direction repeats after this time, and then at this pace.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(120);
/// Asking XInput for a pad that isn't there is slow, so that is done now and then.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// Buttons and left stick as button bits, with the stick's main direction as D-pad.
fn held(buttons: u16, x: i16, y: i16) -> u16 {
    let (x, y) = (i32::from(x), i32::from(y));
    let stick = if x.abs().max(y.abs()) < STICK {
        0
    } else if y.abs() >= x.abs() {
        if y > 0 { 0x0001 } else { 0x0002 }
    } else if x < 0 {
        0x0004
    } else {
        0x0008
    };
    buttons | stick
}

/// Turns the buttons held at a moment into presses.
#[derive(Default)]
struct Presses {
    /// The bits of the last sample. `None` before the first: what is held then was pressed
    /// for something else.
    last: Option<u16>,
    /// When the held direction counts again.
    repeat: Option<Instant>,
}

impl Presses {
    fn step(&mut self, now: Instant, held: u16) -> Vec<Press> {
        let last = self.last.replace(held);
        let mut new = held & !last.unwrap_or(held);
        if held & DIRECTIONS != last.unwrap_or(held) & DIRECTIONS {
            self.repeat = (new & DIRECTIONS != 0).then(|| now + REPEAT_AFTER);
        } else if self.repeat.is_some_and(|t| now >= t) {
            new |= held & DIRECTIONS;
            self.repeat = Some(now + REPEAT_EVERY);
        }
        BUTTONS.iter().filter(|(bit, _)| new & bit != 0).map(|(_, p)| *p).collect()
    }
}

/// The connected gamepads, together.
#[derive(Default)]
pub struct Pads {
    xinput: Option<imp::XInput>,
    connected: [bool; 4],
    looked: Option<Instant>,
    presses: Presses,
}

impl Pads {
    /// What was pressed since the last call.
    pub fn poll(&mut self) -> Vec<Press> {
        let now = Instant::now();
        let look = self.looked.is_none_or(|t| now.duration_since(t) >= LOOK_AGAIN);
        if look {
            self.looked = Some(now);
            if self.xinput.is_none() {
                self.xinput = imp::XInput::load();
            }
        }
        let Some(xinput) = &self.xinput else { return Vec::new() };
        let mut all = 0;
        for (n, connected) in self.connected.iter_mut().enumerate() {
            if *connected || look {
                let state = xinput.state(n as u32);
                *connected = state.is_some();
                all |= state.map_or(0, |(b, x, y)| held(b, x, y));
            }
        }
        self.presses.step(now, all)
    }

    /// The window isn't in front: what is pressed now is for another program.
    pub fn pause(&mut self) {
        self.presses = Presses::default();
    }

    pub fn connected(&self) -> bool {
        self.connected.contains(&true)
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE;

    type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

    /// Loaded when first needed, and only Windows' own copy: emulators bring their own
    /// `xinput1_4.dll`, which may well lie next to this program on a drive.
    pub struct XInput(GetState);

    impl XInput {
        pub fn load() -> Option<Self> {
            let name: Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
            unsafe {
                let dll = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if dll.is_null() {
                    return None;
                }
                let f = GetProcAddress(dll, c"XInputGetState".as_ptr().cast())?;
                // SAFETY: this is the documented signature of XInputGetState
                Some(XInput(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(f)))
            }
        }

        /// Button bits and the left stick of pad `n`, when it is connected.
        pub fn state(&self, n: u32) -> Option<(u16, i16, i16)> {
            unsafe {
                let mut s: XINPUT_STATE = std::mem::zeroed();
                ((self.0)(n, &mut s) == 0).then_some((s.Gamepad.wButtons, s.Gamepad.sThumbLX, s.Gamepad.sThumbLY))
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct XInput;

    impl XInput {
        pub fn load() -> Option<Self> {
            None
        }
        pub fn state(&self, _: u32) -> Option<(u16, i16, i16)> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_count_once_and_directions_repeat() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut p = Presses::default();
        assert_eq!(p.step(at(0), 0x1000), [], "held since before the screen opened");
        assert_eq!(p.step(at(10), 0), []);
        assert_eq!(p.step(at(20), 0x1000), [Press::Accept]);
        assert_eq!(p.step(at(5000), 0x1000), [], "a held button does nothing more");
        assert_eq!(p.step(at(5010), 0), []);

        assert_eq!(p.step(at(6000), 0x0002), [Press::Down]);
        assert_eq!(p.step(at(6300), 0x0002), []);
        assert_eq!(p.step(at(6400), 0x0002), [Press::Down]);
        assert_eq!(p.step(at(6500), 0x0002), []);
        assert_eq!(p.step(at(6520), 0x0002), [Press::Down]);
        // the other direction starts over
        assert_eq!(p.step(at(6530), 0x0001), [Press::Up]);
        assert_eq!(p.step(at(6700), 0x0001), []);
        assert_eq!(p.step(at(6710), 0x0200), [Press::PageDown]);
        assert_eq!(p.step(at(7110), 0x0200), [Press::PageDown], "paging repeats too");
        p.step(at(7200), 0x0001);
        p.step(at(7600), 0x0001);
        // another button doesn't stop the repeating
        assert_eq!(p.step(at(7730), 0x1001), [Press::Up, Press::Accept]);
        assert_eq!(p.step(at(7740), 0), []);
        assert_eq!(p.step(at(9000), 0), []);
    }

    #[test]
    fn a_direction_held_from_before_never_repeats() {
        let start = Instant::now();
        let mut p = Presses::default();
        p.step(start, 0x0001);
        assert_eq!(p.step(start + Duration::from_secs(5), 0x0001), []);
    }

    #[test]
    fn the_stick_is_a_dpad() {
        assert_eq!(held(0, 5000, -9000), 0, "not far enough");
        assert_eq!(held(0, 3000, 30000), 0x0001);
        assert_eq!(held(0, -3000, i16::MIN), 0x0002);
        assert_eq!(held(0, i16::MIN, 20000), 0x0004);
        assert_eq!(held(0x1000, 30000, 0), 0x1008);
    }
}
