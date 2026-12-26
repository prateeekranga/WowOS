//! Keep Awake: the display stays on, and the computer does not go to sleep by itself.
//!
//! It is a request to Windows, which ends when this program does, however that comes about. It holds up nothing that a person
//! does: closing the lid, the power button and Sleep in a menu work as always. On some laptops Windows ends such a request
//! itself while they run on their battery, five minutes after the time that is set for sleep.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::core::PWSTR;

use crate::model::BatteryStatus;
use crate::util::wide;

/// Keeps the computer awake until dropped.
pub struct Awake(HANDLE);

impl Awake {
    /// `why` is what someone finds who asks Windows what keeps the computer awake (`powercfg /requests`). None when Windows
    /// does not take the request.
    pub fn start(why: &str) -> Option<Awake> {
        let mut why = wide(why);
        let reason = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(why.as_mut_ptr()) },
        };
        // SAFETY: the text outlives the call, which copies it; the handle is closed on drop.
        let awake = Awake(unsafe { PowerCreateRequest(&reason) }.ok()?);
        // Both: one keeps the display on, the other the computer from going to sleep.
        // SAFETY: the handle was just made.
        unsafe { PowerSetRequest(awake.0, PowerRequestDisplayRequired).and_then(|()| PowerSetRequest(awake.0, PowerRequestSystemRequired)) }.ok()?;
        Some(awake)
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the handle was made by us and is closed once.
        unsafe {
            let _ = PowerClearRequest(self.0, PowerRequestDisplayRequired);
            let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
            let _ = CloseHandle(self.0);
        }
    }
}

/// The charge, in percent, at which a computer on its battery is not kept awake any longer.
const LOW: u8 = 10;

/// Pure: whether keeping it awake ends by itself, because the battery has just run low or the charger was pulled out when it
/// was. Only then, and not for as long as the battery is low: someone who asks for it at 8 percent knows what they ask for.
pub fn runs_low(before: &BatteryStatus, now: &BatteryStatus) -> bool {
    let low = |battery: &BatteryStatus| battery.present && !battery.charging && battery.percent <= LOW;
    low(now) && !low(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percent: u8, charging: bool) -> BatteryStatus {
        BatteryStatus { present: true, percent, charging, saver: false }
    }

    #[test]
    fn it_ends_when_the_battery_runs_low_and_not_again_while_it_is() {
        assert!(!runs_low(&battery(12, false), &battery(11, false)));
        assert!(runs_low(&battery(11, false), &battery(10, false)));
        assert!(runs_low(&battery(40, false), &battery(3, false)), "after a long pause between two looks");
        assert!(!runs_low(&battery(10, false), &battery(9, false)), "asked for again at ten percent, it stays");
    }

    #[test]
    fn with_a_charger_or_without_a_battery_it_goes_on() {
        assert!(!runs_low(&battery(11, true), &battery(9, true)));
        assert!(runs_low(&battery(9, true), &battery(9, false)), "the charger was pulled out");
        assert!(!runs_low(&battery(9, false), &battery(9, true)));
        assert!(!runs_low(&BatteryStatus::default(), &BatteryStatus::default()), "a desktop computer");
    }

    /// Asks Windows to keep the computer awake for a moment, and takes it back: nothing to be seen, and nothing that stays.
    #[test]
    #[ignore = "keeps this computer awake for a moment"]
    fn live_windows_takes_the_request_and_gives_it_back() {
        let awake = Awake::start("A test of WowOS");
        assert!(awake.is_some());
        drop(awake);
    }
}
