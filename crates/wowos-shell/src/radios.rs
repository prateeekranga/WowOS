//! The radios of the computer, Wi-Fi and Bluetooth: whether they are on, and switching them.
//!
//! Every program may read them. Switching one needs a permission that Windows gives or refuses (Settings, Privacy & security,
//! Radios) and that it may ask the person about, so it is asked for when a person has pressed a switch and at no other time.
//!
//! The calls belong to `Windows.Devices.Radios`, which the `windows` crate has behind a feature that is not one of the enabled
//! ones, and enabling one more builds all of that crate again. So the few that are used are declared here, in the shape the crate
//! itself gives them and with the numbers of Microsoft's published description.

use std::thread;
use std::time::{Duration, Instant};

use windows_core::RuntimeType;
use windows_future::{AsyncStatus, IAsyncOperation};

use crate::model::RadioState;
use raw::{Access, Device};

/// A radio that this program has a switch for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radio {
    Wifi,
    Bluetooth,
}

impl Radio {
    pub fn parse(text: &str) -> Option<Radio> {
        Some(match text {
            "wifi" => Radio::Wifi,
            "bluetooth" => Radio::Bluetooth,
            _ => return None,
        })
    }

    /// The number Windows has for this kind.
    fn kind(self) -> i32 {
        match self {
            Radio::Wifi => 1,
            Radio::Bluetooth => 3,
        }
    }
}

/// Why a radio was not switched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The person, or whoever looks after the computer, does not let apps switch radios.
    NotAllowed,
    /// There is no such radio, a switch on the computer itself holds it, or Windows did not do it.
    Failed,
}

// What Windows has -------------------------------------------------------------------------------

/// How long the list of radios is waited for. It is asked for on the thread that watches the volume and the battery too.
const LIST_WAIT: Duration = Duration::from_secs(2);
/// How long the answer to "may I" is waited for: the person may have been asked, and be reading.
const ASK_WAIT: Duration = Duration::from_secs(60);
/// How long one radio may take to go on or off.
const SWITCH_WAIT: Duration = Duration::from_secs(20);
/// How often a waiting thread looks.
const LOOK_EVERY: Duration = Duration::from_millis(5);

const ALLOWED: i32 = 1;
const DENIED_BY_USER: i32 = 2;
const DENIED_BY_SYSTEM: i32 = 3;

/// `RadioState` as Windows numbers it.
mod raw_state {
    pub const ON: i32 = 1;
    pub const OFF: i32 = 2;
    /// Held off by the computer itself: a switch or its firmware. No program can change that.
    pub const DISABLED: i32 = 3;
}

/// The part of `Windows.Devices.Radios` that is used, in the order in which Windows has it.
#[allow(non_snake_case, non_camel_case_types, dead_code)]
mod raw {
    use windows_collections::IVectorView;
    use windows_core::imp::{ConstBuffer, FactoryCache};
    use windows_core::{HRESULT, IInspectable_Vtbl, Interface, Result, RuntimeName, RuntimeType, Type, TypeKind};
    use windows_future::IAsyncOperation;

    type Raw = *mut core::ffi::c_void;

    windows_core::imp::define_interface!(IRadio, IRadio_Vtbl, 0x252118df_b33e_416a_875f_1cf38ae2d83e);
    impl RuntimeType for IRadio {
        const SIGNATURE: ConstBuffer = ConstBuffer::for_interface::<Self>();
    }
    #[repr(C)]
    pub struct IRadio_Vtbl {
        base: IInspectable_Vtbl,
        SetStateAsync: unsafe extern "system" fn(Raw, i32, *mut Raw) -> HRESULT,
        StateChanged: unsafe extern "system" fn(Raw, Raw, *mut i64) -> HRESULT,
        RemoveStateChanged: unsafe extern "system" fn(Raw, i64) -> HRESULT,
        State: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
        Name: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
        Kind: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
    }

    windows_core::imp::define_interface!(IRadioStatics, IRadioStatics_Vtbl, 0x5fb6a12e_67cb_46ae_aae9_65919f86eff4);
    #[repr(C)]
    pub struct IRadioStatics_Vtbl {
        base: IInspectable_Vtbl,
        GetRadiosAsync: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
        GetDeviceSelector: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
        FromIdAsync: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT,
        RequestAccessAsync: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
    }

    /// `Windows.Devices.Radios.Radio`: one radio of the computer. Windows lets it be used from any thread.
    #[repr(transparent)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Device(windows_core::IUnknown);

    impl RuntimeType for Device {
        const SIGNATURE: ConstBuffer = ConstBuffer::for_class::<Self, IRadio>();
    }
    // SAFETY: the class's own interface, which is what Windows hands out for it.
    unsafe impl Interface for Device {
        type Vtable = <IRadio as Interface>::Vtable;
        const IID: windows_core::GUID = <IRadio as Interface>::IID;
    }
    impl RuntimeName for Device {
        const NAME: &'static str = "Windows.Devices.Radios.Radio";
    }

    /// `RadioAccessStatus`: what Windows says when it is asked for the permission, and when a radio was to be switched.
    #[repr(transparent)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Access(pub i32);

    impl TypeKind for Access {
        type TypeKind = windows_core::CopyType;
    }
    impl RuntimeType for Access {
        const SIGNATURE: ConstBuffer = ConstBuffer::from_slice(b"enum(Windows.Devices.Radios.RadioAccessStatus;i4)");
    }

    impl Device {
        fn statics<R>(work: impl FnOnce(&IRadioStatics) -> Result<R>) -> Result<R> {
            static SHARED: FactoryCache<Device, IRadioStatics> = FactoryCache::new();
            SHARED.call(work)
        }

        pub fn all() -> Result<IAsyncOperation<IVectorView<Device>>> {
            // SAFETY: the call fills the pointer when it succeeds, and what it fills it with is this kind of answer.
            Self::statics(|this| unsafe {
                let mut answer = core::mem::zeroed();
                (Interface::vtable(this).GetRadiosAsync)(this.as_raw(), &mut answer).and_then(|| Type::from_abi(answer))
            })
        }

        /// Asks Windows whether this program may switch radios. It may ask the person.
        pub fn may_switch() -> Result<IAsyncOperation<Access>> {
            // SAFETY: as above.
            Self::statics(|this| unsafe {
                let mut answer = core::mem::zeroed();
                (Interface::vtable(this).RequestAccessAsync)(this.as_raw(), &mut answer).and_then(|| Type::from_abi(answer))
            })
        }

        pub fn kind(&self) -> Result<i32> {
            // SAFETY: the number is valid for the call.
            unsafe {
                let mut kind = 0;
                (Interface::vtable(self).Kind)(self.as_raw(), &mut kind).map(|| kind)
            }
        }

        pub fn state(&self) -> Result<i32> {
            // SAFETY: as above.
            unsafe {
                let mut state = 0;
                (Interface::vtable(self).State)(self.as_raw(), &mut state).map(|| state)
            }
        }

        pub fn set(&self, state: i32) -> Result<IAsyncOperation<Access>> {
            // SAFETY: as for `all`.
            unsafe {
                let mut answer = core::mem::zeroed();
                (Interface::vtable(self).SetStateAsync)(self.as_raw(), state, &mut answer).and_then(|| Type::from_abi(answer))
            }
        }
    }
}

/// Waits for an answer of Windows for at most `limit`. None when it does not come, or is an error.
fn within<T: RuntimeType>(asked: windows_core::Result<IAsyncOperation<T>>, limit: Duration) -> Option<T> {
    let asked = asked.ok()?;
    let started = Instant::now();
    loop {
        match asked.Status().ok()? {
            AsyncStatus::Completed => return asked.GetResults().ok(),
            AsyncStatus::Started if started.elapsed() < limit => thread::sleep(LOOK_EVERY),
            _ => return None,
        }
    }
}

// The radios -------------------------------------------------------------------------------------

/// What several radios of one kind come to for one switch. A second one is a stick in a socket: one that is on is enough for
/// "on", and only when a switch on the computer holds all of them is there nothing to press.
fn together(states: impl IntoIterator<Item = i32>) -> Option<RadioState> {
    let mut all = None;
    for state in states {
        let one = match state {
            raw_state::ON => return Some(RadioState::On),
            raw_state::OFF => RadioState::Off,
            raw_state::DISABLED => RadioState::Blocked,
            // Windows does not know, which is a moment while one comes or goes.
            _ => continue,
        };
        if all != Some(RadioState::Off) {
            all = Some(one);
        }
    }
    all
}

/// The radios Windows has listed, kept so that their state can be read without asking for the list again.
#[derive(Default)]
pub struct Radios {
    devices: Vec<(i32, Device)>,
}

impl Radios {
    /// Asks for the list. One that does not come in time leaves what was known.
    pub fn refresh(&mut self) {
        let Some(list) = within(Device::all(), LIST_WAIT) else { return };
        let count = list.Size().unwrap_or(0);
        self.devices = (0..count).filter_map(|at| list.GetAt(at).ok()).filter_map(|device| Some((device.kind().ok()?, device))).collect();
    }

    /// Whether this kind of radio is on. None when the computer has none.
    pub fn state(&self, radio: Radio) -> Option<RadioState> {
        together(self.of(radio).filter_map(|device| device.state().ok()))
    }

    fn of(&self, radio: Radio) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(move |(kind, _)| *kind == radio.kind()).map(|(_, device)| device)
    }
}

/// Pure: what Windows' answer to a switch, or to the question whether there may be one, comes to.
fn judged(answer: Option<Access>) -> Result<(), Refusal> {
    match answer {
        Some(Access(ALLOWED)) => Ok(()),
        Some(Access(DENIED_BY_USER | DENIED_BY_SYSTEM)) => Err(Refusal::NotAllowed),
        _ => Err(Refusal::Failed),
    }
}

/// Switches a kind of radio on or off, all of them if there are several. For a person's press only: Windows may ask that person
/// whether apps may do this. It takes as long as the radio does, a second or two, so call it from a thread that can wait and
/// that has COM set up.
pub fn switch(radio: Radio, on: bool) -> Result<(), Refusal> {
    // A plain refusal ends it. Anything less than a refusal is left to the switching itself to say.
    if judged(within(Device::may_switch(), ASK_WAIT)) == Err(Refusal::NotAllowed) {
        return Err(Refusal::NotAllowed);
    }
    let mut radios = Radios::default();
    radios.refresh();
    let wanted = if on { raw_state::ON } else { raw_state::OFF };
    let mut outcome = Err(Refusal::Failed);
    for device in radios.of(radio) {
        let one = match device.state() {
            Ok(now) if now == wanted => Ok(()),
            Ok(raw_state::DISABLED) => Err(Refusal::Failed),
            _ => judged(within(device.set(wanted), SWITCH_WAIT)),
        };
        // One that went is enough: a stick that is held off must not make a switch that worked look like one that failed.
        if outcome.is_err() {
            outcome = one;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_two_radios_with_a_switch_have_a_word() {
        assert_eq!(Radio::parse("wifi"), Some(Radio::Wifi));
        assert_eq!(Radio::parse("bluetooth"), Some(Radio::Bluetooth));
        for other in ["", "Wifi", "fm", "cellular", "wifi "] {
            assert_eq!(Radio::parse(other), None, "{other:?}");
        }
    }

    #[test]
    fn several_radios_of_a_kind_make_one_switch() {
        use raw_state::{DISABLED, OFF, ON};
        assert_eq!(together([]), None, "the computer has none");
        assert_eq!(together([ON]), Some(RadioState::On));
        assert_eq!(together([OFF]), Some(RadioState::Off));
        assert_eq!(together([DISABLED]), Some(RadioState::Blocked));
        assert_eq!(together([OFF, ON]), Some(RadioState::On));
        assert_eq!(together([DISABLED, OFF]), Some(RadioState::Off), "the second one can still be switched");
        assert_eq!(together([OFF, DISABLED]), Some(RadioState::Off));
        assert_eq!(together([0]), None, "Windows does not know");
        assert_eq!(together([0, OFF]), Some(RadioState::Off));
    }

    #[test]
    fn only_a_plain_yes_counts_as_one() {
        assert_eq!(judged(Some(Access(ALLOWED))), Ok(()));
        assert_eq!(judged(Some(Access(DENIED_BY_USER))), Err(Refusal::NotAllowed));
        assert_eq!(judged(Some(Access(DENIED_BY_SYSTEM))), Err(Refusal::NotAllowed));
        assert_eq!(judged(Some(Access(0))), Err(Refusal::Failed));
        assert_eq!(judged(None), Err(Refusal::Failed), "no answer in time");
    }

    /// Reads this computer's radios. It switches nothing and asks for no permission.
    #[test]
    #[ignore = "asks Windows about this computer's radios"]
    fn live_the_radios_can_be_read() {
        let _com = crate::com::ComGuard::multithreaded();
        let mut radios = Radios::default();
        let started = Instant::now();
        radios.refresh();
        println!("list: {} radios in {} ms", radios.devices.len(), started.elapsed().as_millis());
        for round in 0..3 {
            let started = Instant::now();
            let (wifi, bluetooth) = (radios.state(Radio::Wifi), radios.state(Radio::Bluetooth));
            println!("round {round}: Wi-Fi {wifi:?}, Bluetooth {bluetooth:?}, read in {} us", started.elapsed().as_micros());
        }
        let started = Instant::now();
        radios.refresh();
        println!("list again: {} ms", started.elapsed().as_millis());
    }
}
