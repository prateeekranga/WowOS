//! What the status area and the Control Hub show: battery, network, radios, sound, display brightness,
//! typing language and whatever is playing.
//!
//! Everything is read on one worker thread, which also carries out changes (volume, brightness,
//! play and pause) so that the objects involved are only ever used from the thread that made them.
//! One change is not made here: a radio takes seconds to go on or off (see [`crate::radios::switch`]).

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as MediaSession,
    GlobalSystemMediaTransportControlsSessionManager as MediaManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SISO639LANGNAME2};
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle,
    WlanQueryInterface, wlan_interface_state_connected, wlan_intf_opcode_current_connection,
};
use windows::Win32::Networking::NetworkListManager::{
    INetwork, INetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET, NLM_ENUM_NETWORK_CONNECTED,
    NetworkListManager,
};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{PCWSTR, w};

use crate::apps;
use crate::awake::{self, Awake};
use crate::com::ComGuard;
use crate::load::{Load, Meter};
use crate::model::{AppSound, BatteryStatus, MediaStatus, NetworkKind, NetworkStatus, SystemStatus};
use crate::radios::{Radio, Radios};
use crate::sound;
use crate::util::from_wide;

// Battery ---------------------------------------------------------------------------------------

/// Reads the raw power report into what the status area shows.
pub(crate) fn battery_from(raw: &SYSTEM_POWER_STATUS) -> BatteryStatus {
    const NO_BATTERY: u8 = 128;
    const CHARGING: u8 = 8;
    const UNKNOWN: u8 = 255;
    let present = raw.BatteryFlag != UNKNOWN && raw.BatteryFlag & NO_BATTERY == 0 && raw.BatteryLifePercent != UNKNOWN;
    if !present {
        return BatteryStatus::default();
    }
    BatteryStatus {
        present: true,
        percent: raw.BatteryLifePercent.min(100),
        // Plugged in counts as charging even when the battery is full and no longer taking charge.
        charging: raw.BatteryFlag & CHARGING != 0 || raw.ACLineStatus == 1,
        saver: raw.SystemStatusFlag & 1 != 0,
    }
}

pub fn battery() -> BatteryStatus {
    let mut raw = SYSTEM_POWER_STATUS::default();
    // SAFETY: `raw` is valid for the call.
    match unsafe { GetSystemPowerStatus(&mut raw) } {
        Ok(()) => battery_from(&raw),
        Err(_) => BatteryStatus::default(),
    }
}

// Network ---------------------------------------------------------------------------------------

/// Signal quality, 0 to 100, as bars 0 to 4.
pub(crate) fn bars(quality: u32) -> u8 {
    match quality {
        0 => 0,
        1..=25 => 1,
        26..=50 => 2,
        51..=75 => 3,
        _ => 4,
    }
}

/// The connected Wi-Fi network, if there is one: (name, bars).
///
/// Windows only reveals the name and signal to programs allowed to use location; without that the
/// name is empty and the signal is shown as full.
fn wifi() -> Option<(String, u8)> {
    // SAFETY: every pointer handed back by the WLAN service is checked before use and freed after.
    unsafe {
        let mut version = 0u32;
        let mut client = HANDLE::default();
        if WlanOpenHandle(2, None, &mut version, &mut client) != 0 {
            return None;
        }
        let mut found = None;
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(client, None, &mut list) == 0 && !list.is_null() {
            let count = (*list).dwNumberOfItems as usize;
            let first = (&raw const (*list).InterfaceInfo).cast::<windows::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO>();
            for i in 0..count {
                let interface = &*first.add(i);
                if interface.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut size = 0u32;
                let mut data: *mut c_void = std::ptr::null_mut();
                let status = WlanQueryInterface(
                    client,
                    &interface.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    None,
                );
                if status == 0 && !data.is_null() && size as usize >= size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                    let connection = &*data.cast::<WLAN_CONNECTION_ATTRIBUTES>();
                    let ssid = &connection.wlanAssociationAttributes.dot11Ssid;
                    let length = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
                    let name = String::from_utf8_lossy(&ssid.ucSSID[..length]).into_owned();
                    found = Some((name, bars(connection.wlanAssociationAttributes.wlanSignalQuality)));
                } else {
                    found = Some((String::new(), 4));
                }
                if !data.is_null() {
                    WlanFreeMemory(data);
                }
                break;
            }
            WlanFreeMemory(list.cast());
        }
        WlanCloseHandle(client, None);
        found
    }
}

/// The most networks counted. A computer is on one or two.
const MOST_NETWORKS: u32 = 16;

struct Network {
    manager: Option<INetworkListManager>,
}

impl Network {
    fn new() -> Self {
        // SAFETY: COM call on a thread that has initialised COM.
        Network { manager: unsafe { CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok() } }
    }

    fn read(&self) -> NetworkStatus {
        let Some(manager) = &self.manager else {
            return NetworkStatus::default();
        };
        // SAFETY: as above.
        unsafe {
            let connectivity = manager.GetConnectivity().map(|c| c.0).unwrap_or(0);
            if connectivity == 0 {
                return NetworkStatus::default();
            }
            let internet = connectivity & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0;
            // The first network gives the name; the others are only counted.
            let (mut profile, mut networks) = (String::new(), 0u32);
            if let Ok(connected) = manager.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) {
                while networks < MOST_NETWORKS {
                    let mut one: [Option<INetwork>; 1] = [None];
                    // At the end the call succeeds and gives nothing.
                    let Some(network) = connected.Next(&mut one, None).ok().and_then(|()| one[0].take()) else { break };
                    if networks == 0 {
                        profile = network.GetName().map(|name| name.to_string()).unwrap_or_default();
                    }
                    networks += 1;
                }
            }
            match wifi() {
                Some((name, bars)) => NetworkStatus {
                    kind: NetworkKind::Wifi,
                    name: if name.is_empty() { profile } else { name },
                    bars,
                    internet,
                    networks,
                },
                None => NetworkStatus { kind: NetworkKind::Ethernet, name: profile, bars: 4, internet, networks },
            }
        }
    }
}

// Typing language -------------------------------------------------------------------------------

/// The language of the keyboard layout in the app being used, as three capitals ("ENG"). Empty
/// when only one layout is installed, since there is then nothing to tell apart.
pub fn language() -> String {
    // SAFETY: buffers are sized for the calls that fill them.
    unsafe {
        if GetKeyboardLayoutList(None) < 2 {
            return String::new();
        }
        let front = GetForegroundWindow();
        let thread = if front.is_invalid() { 0 } else { GetWindowThreadProcessId(front, None) };
        let layout = GetKeyboardLayout(thread);
        let language = (layout.0 as usize & 0xFFFF) as u32;
        let mut locale = [0u16; 85];
        if LCIDToLocaleName(language, Some(&mut locale), 0) == 0 {
            return String::new();
        }
        let mut code = [0u16; 9];
        if GetLocaleInfoEx(PCWSTR(locale.as_ptr()), LOCALE_SISO639LANGNAME2, Some(&mut code)) == 0 {
            return String::new();
        }
        from_wide(&code).to_uppercase()
    }
}

// Display brightness ----------------------------------------------------------------------------

const QUERY_BRIGHTNESS: u32 = 0x0023_0498;
const SET_BRIGHTNESS: u32 = 0x0023_049C;

/// The lowest level that is ever sent to the backlight, in percent. Many laptop panels go black at
/// 0, and a person who dragged the slider to its end would then have to find the way back blind.
const MIN_BACKLIGHT: u8 = 5;

/// The percent to send for a slider value, or `None` when the value is not a number (a NaN would
/// otherwise turn into 0). Values outside 0 to 1 are held to it, and nothing goes below
/// [`MIN_BACKLIGHT`].
fn backlight_percent(level: f32) -> Option<u8> {
    level.is_finite().then(|| ((level.clamp(0.0, 1.0) * 100.0).round() as u8).max(MIN_BACKLIGHT))
}

/// The built-in display's backlight. Desktop monitors do not have one that Windows can reach this way.
struct Backlight(HANDLE);

impl Backlight {
    fn open() -> Option<Backlight> {
        // SAFETY: the name is a literal; the handle is closed on drop.
        unsafe {
            CreateFileW(
                w!(r"\\.\LCD"),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()
        .map(Backlight)
    }

    /// 0 to 1.
    fn read(&self) -> Option<f32> {
        // Policy, level on mains power, level on battery.
        let mut out = [0u8; 3];
        let mut returned = 0u32;
        // SAFETY: the buffer is valid for the size given.
        unsafe {
            DeviceIoControl(self.0, QUERY_BRIGHTNESS, None, 0, Some(out.as_mut_ptr().cast()), 3, Some(&mut returned), None).ok()?;
        }
        if returned < 3 {
            return None;
        }
        let on_mains = battery_line_is_mains();
        let level = if on_mains { out[1] } else { out[2] };
        Some(f32::from(level.min(100)) / 100.0)
    }

    /// Sets the level, 0 to 1 (never below [`MIN_BACKLIGHT`]). Gives back the level that was set, as
    /// `read` would report it, or `None` when nothing was sent or the driver refused.
    fn set(&self, level: f32) -> Option<f32> {
        let value = backlight_percent(level)?;
        // Apply to both power sources so the display does not jump when the charger is pulled.
        let input = [3u8, value, value];
        let mut returned = 0u32;
        // SAFETY: as above.
        unsafe { DeviceIoControl(self.0, SET_BRIGHTNESS, Some(input.as_ptr().cast()), 3, None, 0, Some(&mut returned), None) }.ok()?;
        Some(f32::from(value) / 100.0)
    }
}

impl Drop for Backlight {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by us and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn battery_line_is_mains() -> bool {
    let mut raw = SYSTEM_POWER_STATUS::default();
    // SAFETY: `raw` is valid for the call.
    unsafe { GetSystemPowerStatus(&mut raw) }.is_ok() && raw.ACLineStatus != 0
}

// Now playing -----------------------------------------------------------------------------------

/// What to do to whatever is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaAction {
    Previous,
    Toggle,
    Next,
}

impl MediaAction {
    pub fn parse(text: &str) -> Option<MediaAction> {
        Some(match text {
            "previous" => MediaAction::Previous,
            "toggle" => MediaAction::Toggle,
            "next" => MediaAction::Next,
            _ => return None,
        })
    }
}

struct Media {
    manager: Option<MediaManager>,
    /// App ids to display names; looking one up is slow enough to remember.
    names: Vec<(String, String)>,
}

impl Media {
    fn new() -> Self {
        Media { manager: MediaManager::RequestAsync().and_then(|request| request.join()).ok(), names: Vec::new() }
    }

    fn session(&self) -> Option<MediaSession> {
        self.manager.as_ref()?.GetCurrentSession().ok()
    }

    fn app_name(&mut self, id: &str) -> String {
        if let Some((_, name)) = self.names.iter().find(|(known, _)| known == id) {
            return name.clone();
        }
        let name = apps::apps_folder_name(id).unwrap_or_else(|| {
            // Programs without a registered id report their file name instead.
            let stem = apps::file_stem(id);
            apps::title_case(&stem)
        });
        if self.names.len() > 32 {
            self.names.clear();
        }
        self.names.push((id.to_owned(), name.clone()));
        name
    }

    fn read(&mut self) -> Option<MediaStatus> {
        let session = self.session()?;
        let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = properties.Title().map(|s| s.to_string()).unwrap_or_default();
        let artist = properties.Artist().map(|s| s.to_string()).unwrap_or_default();
        if title.is_empty() && artist.is_empty() {
            return None;
        }
        let info = session.GetPlaybackInfo().ok()?;
        let controls = info.Controls().ok();
        let app = session.SourceAppUserModelId().map(|s| s.to_string()).unwrap_or_default();
        Some(MediaStatus {
            title,
            artist,
            app: self.app_name(&app),
            playing: info.PlaybackStatus().is_ok_and(|s| s == PlaybackStatus::Playing),
            can_previous: controls.as_ref().is_some_and(|c| c.IsPreviousEnabled().unwrap_or(false)),
            can_next: controls.as_ref().is_some_and(|c| c.IsNextEnabled().unwrap_or(false)),
        })
    }

    fn control(&self, action: MediaAction) {
        if let Some(session) = self.session() {
            let request = match action {
                MediaAction::Previous => session.TrySkipPreviousAsync(),
                MediaAction::Toggle => session.TryTogglePlayPauseAsync(),
                MediaAction::Next => session.TrySkipNextAsync(),
            };
            let _ = request.and_then(|r| r.join());
        }
    }
}

// The watcher -----------------------------------------------------------------------------------

/// A request to the status thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SetVolume(f32),
    ToggleMute,
    SetBrightness(f32),
    Media(MediaAction),
    /// Keep the display on and the computer from going to sleep, or stop doing so.
    KeepAwake(bool),
    /// Read all outputs and the apps that have sound now, and again every second until told to stop.
    /// Only the part of the Control Hub that shows them needs them.
    WatchSound(bool),
    /// Read the load of the processor and the memory every second until told to stop. Only the part of the Control Hub that shows
    /// the readings needs them.
    WatchLoad(bool),
    /// Let sound come out of the output with this id.
    ChooseOutput(String),
    /// How loud the app with this id is.
    SetAppVolume(String, f32),
    MuteApp(String, bool),
    /// Read the dearer values again now (network, radios, output, backlight, now playing), which
    /// otherwise wait for their turn every few seconds. Sent when the Control Hub opens, so what it
    /// shows is current, and when a radio has been switched.
    Refresh,
    Stop,
}

/// How often the loop takes a pass. Volume, language and battery are read on every one: a charger
/// being plugged in or a volume key being pressed is something people watch the bar for.
const TICK: Duration = Duration::from_secs(1);
/// The dearer values (network, radios, backlight, now playing: calls to other services, one of them
/// waiting for another program) are read every this many ticks.
const SLOW_EVERY: u32 = 5;
/// What can be plugged in, the output that is used and the radios there are, is looked for again
/// every this many ticks. A multiple of `SLOW_EVERY`, so the two share a clock.
const DEVICE_EVERY: u32 = 20;
const _: () = assert!(DEVICE_EVERY % SLOW_EVERY == 0);

/// What a pass of the loop has to read besides what every pass reads (volume, language, battery).
///
/// Only a timeout advances the clock that [`Due::after_tick`] reads, and a command makes due only
/// its own value ([`Due::for_command`]). Deciding it before waiting, from a count that stops while
/// commands keep coming, made every message of a slider drag that began on a slow tick repeat the
/// whole slow read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Due {
    /// Network, radios, backlight and now playing, together.
    slow: bool,
    /// The output that is used and the list of radios, again.
    device: bool,
    /// The backlight alone: a change was just made and what the panel is at is not known.
    brightness: bool,
    /// The media session alone: a button was just pressed.
    media: bool,
    /// All outputs and the apps that have sound.
    sound: bool,
    /// The load of the processor and the memory.
    load: bool,
}

impl Due {
    /// The first pass reads everything, so the status area starts complete and does not wait a
    /// whole slow period for its network, backlight and now playing.
    const FIRST: Due = Due { slow: true, device: true, brightness: false, media: false, sound: false, load: false };

    /// What the tick that has just run out makes due. `tick` counts timeouts from 1 (see [`next_tick`]);
    /// `sound` is whether somebody looks at the apps that have sound, `load` whether somebody looks at the readings of the processor.
    fn after_tick(tick: u32, sound: bool, load: bool) -> Due {
        Due { slow: tick % SLOW_EVERY == 0, device: tick % DEVICE_EVERY == 0, sound, load, ..Due::default() }
    }

    /// What a command makes due, beyond what every pass reads: its own value and nothing else. The
    /// volume and the mute are read on every pass. A change of the brightness or of an app's volume
    /// shows the level that was asked for (see the loop), so it makes nothing due unless the driver
    /// refuses it.
    fn for_command(command: &Command) -> Due {
        match command {
            Command::Media(_) => Due { media: true, ..Due::default() },
            Command::Refresh => Due { slow: true, device: true, ..Due::default() },
            // Another output has another volume, and the apps are listed with what they have on it.
            Command::ChooseOutput(_) => Due { device: true, sound: true, ..Due::default() },
            Command::WatchSound(on) => Due { sound: *on, ..Due::default() },
            // Read at once, and again on every tick that follows.
            Command::WatchLoad(on) => Due { load: *on, ..Due::default() },
            Command::SetVolume(_)
            | Command::ToggleMute
            | Command::SetBrightness(_)
            | Command::KeepAwake(_)
            | Command::SetAppVolume(..)
            | Command::MuteApp(..)
            | Command::Stop => Due::default(),
        }
    }

    fn or(self, other: Due) -> Due {
        Due {
            slow: self.slow || other.slow,
            device: self.device || other.device,
            brightness: self.brightness || other.brightness,
            media: self.media || other.media,
            sound: self.sound || other.sound,
            load: self.load || other.load,
        }
    }

    /// Whether the backlight is read.
    fn backlight(self) -> bool {
        self.slow || self.brightness
    }

    /// Whether the media session is read.
    fn media(self) -> bool {
        self.slow || self.media
    }
}

/// The tick after `tick`: 1, 2 ... `DEVICE_EVERY`, then 1 again. The count turns over where the
/// slow and the device cycle both begin again, so it never overflows and never skips.
fn next_tick(tick: u32) -> u32 {
    if tick >= DEVICE_EVERY { 1 } else { tick + 1 }
}

/// A slider sends many levels in a row, and only the newest of a run matters: the ones before it
/// are already out of date. A run of the same kind collapses to its last member; everything else
/// keeps its place, so a mute between two volume levels is not moved across them.
fn newest_of_runs(mut commands: Vec<Command>) -> Vec<Command> {
    // `dedup_by` hands over the later element first and removes it when the closure says yes.
    commands.dedup_by(|later, earlier| match (&*later, earlier) {
        (Command::SetVolume(level), Command::SetVolume(old)) | (Command::SetBrightness(level), Command::SetBrightness(old)) => {
            *old = *level;
            true
        }
        (Command::SetAppVolume(app, level), Command::SetAppVolume(same, old)) if app == same => {
            *old = *level;
            true
        }
        _ => false,
    });
    commands
}

/// What Windows tells someone who asks what keeps the computer awake.
const WHY_AWAKE: &str = "Keep Awake is on in WowOS's Control Hub";

/// The row of an app in what is shown of the sound, if that is shown.
fn row_of<'a>(status: &'a mut SystemStatus, app: &str) -> Option<&'a mut AppSound> {
    status.sound.as_mut()?.apps.iter_mut().find(|row| row.id == app)
}

/// Watches the system's status on its own thread and reports each change.
pub struct Watcher {
    sender: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

/// Starts or stops taking the load. Asked to watch while it is watched changes nothing: a new meter would have no look to compare the
/// next one with, so the processor's share would be empty again for a second, and the readings that are shown would be thrown away, for a
/// page that asks again each time its part of the hub comes into view.
fn watch_load(meter: &mut Option<Meter>, load: &mut Option<Load>, on: bool) {
    if on == meter.is_some() {
        return;
    }
    *meter = on.then(Meter::new);
    *load = None;
}

/// The step of a pass that reads the load: a look when one is due and the load is still watched. A watch that was ended in the same pass
/// (the commands are taken before this) is not read once more, and a meter that Windows would not answer leaves the load empty.
fn take_load(meter: &mut Option<Meter>, load: &mut Option<Load>, due: Due) {
    if due.load
        && let Some(meter) = meter.as_mut()
    {
        *load = meter.read();
    }
}

impl Watcher {
    pub fn start(mut notify: impl FnMut(&SystemStatus) + Send + 'static) -> Watcher {
        let (sender, receiver) = mpsc::channel::<Command>();
        let thread = thread::Builder::new()
            .name("wowos-status".into())
            .spawn(move || {
                let _com = ComGuard::multithreaded();
                let mut volume = sound::Main::default();
                let mut mixer = sound::Mixer::default();
                let network = Network::new();
                let mut radios = Radios::default();
                let mut media = Media::new();
                let backlight = Backlight::open();
                let mut awake: Option<Awake> = None;
                // Being there is what says that the load is watched.
                let mut meter: Option<Meter> = None;
                let mut last: Option<SystemStatus> = None;
                let mut status = SystemStatus::default();
                let mut tick = 0u32;
                let mut first = true;
                loop {
                    // The first pass does not wait, and reads everything.
                    let mut due = if first { Due::FIRST } else { Due::default() };
                    let wait = if first { Duration::ZERO } else { TICK };
                    first = false;
                    let mut commands = Vec::new();
                    match receiver.recv_timeout(wait) {
                        Ok(command) => {
                            // Take whatever else is queued as well, so a slider's run of levels can be merged.
                            commands.push(command);
                            commands.extend(receiver.try_iter());
                        }
                        // Only a timeout moves the clock; a command never does.
                        Err(RecvTimeoutError::Timeout) => {
                            tick = next_tick(tick);
                            due = due.or(Due::after_tick(tick, status.sound.is_some(), meter.is_some()));
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    if commands.contains(&Command::Stop) {
                        break;
                    }
                    for command in newest_of_runs(commands) {
                        due = due.or(Due::for_command(&command));
                        match command {
                            Command::SetVolume(level) => volume.set_level(level),
                            Command::ToggleMute => volume.toggle_mute(),
                            Command::SetBrightness(level) => {
                                if let Some(backlight) = &backlight {
                                    match backlight.set(level) {
                                        // Show the level that was asked for and leave the reading to the slow pass: the
                                        // panel's own answer straight after a write can still be the old level, and a
                                        // drag sends many of these.
                                        Some(set) => status.brightness = Some(set),
                                        // Refused (or not a number): find out what the panel is at.
                                        None => due.brightness = true,
                                    }
                                }
                            }
                            Command::Media(action) => media.control(action),
                            Command::KeepAwake(on) => {
                                // What was there is let go of either way: there is never more than one.
                                awake = None;
                                if on {
                                    awake = Awake::start(WHY_AWAKE);
                                    if awake.is_none() {
                                        log::warn!("status: Windows did not take the request to keep the computer awake");
                                    }
                                }
                            }
                            // Being there is what says that it is watched; the reading comes below.
                            Command::WatchSound(on) => {
                                status.sound = on.then(Default::default);
                                if !on {
                                    mixer.let_go();
                                }
                            }
                            // What was shown of it goes with it; the reading comes below.
                            Command::WatchLoad(on) => watch_load(&mut meter, &mut status.load, on),
                            Command::ChooseOutput(id) => {
                                if !sound::choose(&id) {
                                    log::warn!("status: the output was not changed");
                                }
                            }
                            // As with the brightness, the level that was asked for is shown and the reading left to the tick.
                            Command::SetAppVolume(app, level) => {
                                mixer.set_level(&app, level);
                                if let Some(row) = row_of(&mut status, &app).filter(|_| level.is_finite()) {
                                    row.level = level.clamp(0.0, 1.0);
                                    row.muted &= level <= 0.0;
                                }
                            }
                            Command::MuteApp(app, muted) => {
                                mixer.set_muted(&app, muted);
                                if let Some(row) = row_of(&mut status, &app) {
                                    row.muted = muted;
                                }
                            }
                            Command::Refresh | Command::Stop => {}
                        }
                    }
                    if due.device {
                        volume.refresh();
                        radios.refresh();
                    }
                    status.volume = volume.read();
                    if status.output.as_ref() != volume.output() {
                        status.output = volume.output().cloned();
                    }
                    if due.sound && status.sound.is_some() {
                        status.sound = Some(mixer.details());
                    }
                    take_load(&mut meter, &mut status.load, due);
                    status.language = language();
                    let charge = battery();
                    if awake.is_some() && awake::runs_low(&status.battery, &charge) {
                        log::info!("status: the battery is low; the computer is not kept awake any longer");
                        awake = None;
                    }
                    status.battery = charge;
                    status.awake = awake.is_some();
                    if due.slow {
                        status.network = network.read();
                        status.wifi = radios.state(Radio::Wifi);
                        status.bluetooth = radios.state(Radio::Bluetooth);
                    }
                    if due.backlight() {
                        status.brightness = backlight.as_ref().and_then(Backlight::read);
                    }
                    if due.media() {
                        status.media = media.read();
                    }
                    if last.as_ref() != Some(&status) {
                        notify(&status);
                        last = Some(status.clone());
                    }
                }
            })
            .ok();
        Watcher { sender, thread }
    }

    pub fn send(&self, command: Command) {
        let _ = self.sender.send(command);
    }
}

/// How long quitting waits for the status thread. It calls into Windows services whose answers it
/// waits for without a limit (the media session above all), so a stuck one must not hold the
/// program open: a program that cannot end keeps the single-instance claim and every later start
/// finds the claim taken.
const STOP_WAIT: Duration = Duration::from_secs(2);
/// How often the wait looks at the thread. Only quitting waits, so this costs nothing while idle.
const STOP_POLL: Duration = Duration::from_millis(20);

/// Waits up to `wait` for `thread` to end. Returns true if it ended (it is then joined). Otherwise
/// returns false and drops the handle, which lets the thread go on by itself; the caller is about to
/// end the process anyway.
fn finish_within(thread: JoinHandle<()>, wait: Duration) -> bool {
    let started = Instant::now();
    loop {
        if thread.is_finished() {
            // Finished, so this returns at once; a panic in the thread (which aborts a release
            // build anyway) is of no interest to the one waiting.
            let _ = thread.join();
            return true;
        }
        let waited = started.elapsed();
        if waited >= wait {
            return false;
        }
        thread::sleep(STOP_POLL.min(wait.saturating_sub(waited)));
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.sender.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            if !finish_within(thread, STOP_WAIT) {
                log::warn!("the status thread did not stop in time; leaving it");
            }
        }
    }
}

/// One reading of everything, for diagnostics. Slow; the shell uses [`Watcher`].
pub fn read_once() -> SystemStatus {
    let mut volume = sound::Main::default();
    let mut radios = Radios::default();
    radios.refresh();
    SystemStatus {
        battery: battery(),
        network: Network::new().read(),
        wifi: radios.state(Radio::Wifi),
        bluetooth: radios.state(Radio::Bluetooth),
        volume: volume.read(),
        output: volume.output().cloned(),
        sound: Some(sound::Mixer::default().details()),
        brightness: Backlight::open().as_ref().and_then(Backlight::read),
        media: Media::new().read(),
        language: language(),
        awake: false,
        load: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(line: u8, flag: u8, percent: u8, saver: u8) -> SYSTEM_POWER_STATUS {
        SYSTEM_POWER_STATUS { ACLineStatus: line, BatteryFlag: flag, BatteryLifePercent: percent, SystemStatusFlag: saver, ..Default::default() }
    }

    #[test]
    fn a_desktop_has_no_battery() {
        assert!(!battery_from(&power(1, 128, 255, 0)).present);
        assert!(!battery_from(&power(1, 255, 255, 0)).present);
    }

    #[test]
    fn a_laptop_reports_charge_and_charging() {
        let on_battery = battery_from(&power(0, 1, 76, 0));
        assert_eq!((on_battery.present, on_battery.percent, on_battery.charging, on_battery.saver), (true, 76, false, false));
        let charging = battery_from(&power(1, 8, 40, 0));
        assert!(charging.charging);
        let full_on_mains = battery_from(&power(1, 1, 100, 0));
        assert!(full_on_mains.charging);
        let saving = battery_from(&power(0, 4, 12, 1));
        assert!(saving.saver && !saving.charging);
    }

    #[test]
    fn signal_quality_becomes_bars() {
        assert_eq!([bars(0), bars(1), bars(25), bars(26), bars(60), bars(76), bars(100)], [0, 1, 1, 2, 3, 4, 4]);
    }

    #[test]
    fn a_run_of_levels_collapses_to_the_newest() {
        use Command::{SetBrightness as Bri, SetVolume as Vol};
        assert_eq!(newest_of_runs(vec![Vol(0.1), Vol(0.2), Bri(0.3), Bri(0.4), Vol(0.5)]), vec![Vol(0.2), Bri(0.4), Vol(0.5)]);
        assert_eq!(newest_of_runs(vec![Vol(0.1), Vol(0.2), Vol(0.3), Vol(0.4)]), vec![Vol(0.4)]);
        assert_eq!(newest_of_runs(vec![Bri(0.9), Bri(0.1)]), vec![Bri(0.1)]);
        assert_eq!(newest_of_runs(Vec::new()), Vec::<Command>::new());
        assert_eq!(newest_of_runs(vec![Vol(0.7)]), vec![Vol(0.7)]);
    }

    #[test]
    fn other_commands_keep_their_place_and_their_number() {
        use Command::{Media, Refresh, SetBrightness as Bri, SetVolume as Vol, ToggleMute};
        // A mute between two levels is not moved across them.
        let apart = vec![Vol(0.1), ToggleMute, Vol(0.3)];
        assert_eq!(newest_of_runs(apart.clone()), apart);
        // Different kinds do not merge into each other.
        let mixed = vec![Bri(0.1), Vol(0.2), Bri(0.3), Vol(0.4)];
        assert_eq!(newest_of_runs(mixed.clone()), mixed);
        // Two presses of "next" are two skips.
        let presses = vec![Media(MediaAction::Next), Media(MediaAction::Next), Refresh, Refresh, ToggleMute, ToggleMute];
        assert_eq!(newest_of_runs(presses.clone()), presses);
        // A run on either side of a mute collapses on its own side.
        assert_eq!(newest_of_runs(vec![Vol(0.1), Vol(0.2), ToggleMute, Vol(0.3), Vol(0.4)]), vec![Vol(0.2), ToggleMute, Vol(0.4)]);
    }

    #[test]
    fn the_levels_of_an_app_collapse_with_each_other_and_not_with_those_of_another() {
        use Command::{MuteApp, SetAppVolume, SetVolume as Vol};
        let of = |app: &str, level| SetAppVolume(app.into(), level);
        assert_eq!(newest_of_runs(vec![of("a", 0.1), of("a", 0.2), of("b", 0.3), of("b", 0.4), of("a", 0.5)]), vec![of("a", 0.2), of("b", 0.4), of("a", 0.5)]);
        // Neither the volume of the computer nor a mute is moved across them.
        let mixed = vec![of("a", 0.1), Vol(0.2), of("a", 0.3), MuteApp("a".into(), true), of("a", 0.0)];
        assert_eq!(newest_of_runs(mixed.clone()), mixed);
    }

    #[test]
    fn the_first_tick_is_not_slow_and_the_fifth_is() {
        for tick in 1..SLOW_EVERY {
            assert_eq!(Due::after_tick(tick, false, false), Due::default(), "tick {tick}");
        }
        assert_eq!(Due::after_tick(5, false, false), Due { slow: true, ..Due::default() });
        assert_eq!(Due::after_tick(10, false, false), Due { slow: true, ..Due::default() });
        assert_eq!(Due::after_tick(15, false, false), Due { slow: true, ..Due::default() });
        assert_eq!(Due::after_tick(1, false, false), Due::default());
        assert_eq!(Due::after_tick(19, false, false), Due::default());
    }

    #[test]
    fn the_apps_that_have_sound_are_read_every_tick_while_somebody_looks_and_never_otherwise() {
        for tick in 1..=DEVICE_EVERY {
            assert!(Due::after_tick(tick, true, false).sound, "tick {tick}");
            assert!(!Due::after_tick(tick, false, false).sound, "tick {tick}");
        }
        assert!(!Due::FIRST.sound);
        // The other values keep their own clock.
        assert_eq!(Due::after_tick(1, true, false), Due { sound: true, ..Due::default() });
        assert!(Due::for_command(&Command::WatchSound(true)).sound, "at once, and not a second later");
        assert_eq!(Due::for_command(&Command::WatchSound(false)), Due::default());
    }

    #[test]
    fn the_load_is_read_every_tick_while_somebody_looks_and_never_otherwise() {
        for tick in 1..=DEVICE_EVERY {
            assert!(Due::after_tick(tick, false, true).load, "tick {tick}");
            assert!(!Due::after_tick(tick, false, false).load, "tick {tick}");
        }
        assert!(!Due::FIRST.load);
        // The sound and the other values keep their own clocks.
        assert_eq!(Due::after_tick(1, false, true), Due { load: true, ..Due::default() });
        assert_eq!(Due::after_tick(1, true, true), Due { sound: true, load: true, ..Due::default() });
        assert!(Due::for_command(&Command::WatchLoad(true)).load, "at once, and not a second later");
        assert_eq!(Due::for_command(&Command::WatchLoad(false)), Due::default());
        assert!(!Due::for_command(&Command::WatchLoad(true)).sound && !Due::for_command(&Command::WatchSound(true)).load);
    }

    #[test]
    fn asking_to_watch_the_load_again_keeps_the_meter_and_what_was_read() {
        let reading = Load { processor: Some(12), memory: 40, used: 6.4, total: 15.8 };
        let (mut meter, mut load) = (None, None);
        watch_load(&mut meter, &mut load, false);
        assert!(meter.is_none() && load.is_none(), "stopping what is not watched is nothing");

        watch_load(&mut meter, &mut load, true);
        assert!(meter.is_some());
        load = Some(reading);
        watch_load(&mut meter, &mut load, true);
        assert!(meter.is_some());
        assert_eq!(load, Some(reading), "asked again, it goes on as it was");

        // Stopping takes the meter and what was shown with it, and the next start is a new one.
        watch_load(&mut meter, &mut load, false);
        assert!(meter.is_none() && load.is_none());
        watch_load(&mut meter, &mut load, false);
        assert!(meter.is_none() && load.is_none());
        watch_load(&mut meter, &mut load, true);
        assert!(meter.is_some() && load.is_none(), "a new meter has no reading yet");
    }

    #[test]
    fn the_load_is_taken_only_when_due_and_not_once_more_after_the_watch_ended_in_the_same_pass() {
        static HERE: crate::load::Counts = crate::load::Counts::new();
        let due = Due { load: true, ..Due::default() };
        let (mut meter, mut load) = (Some(Meter::counting(&HERE)), None);
        assert_eq!(HERE.meters(), 1);

        take_load(&mut meter, &mut load, Due::default());
        assert!(load.is_none() && HERE.reads() == 0, "nothing is due, so nothing is read");

        take_load(&mut meter, &mut load, due);
        assert_eq!(HERE.reads(), 1);
        let first = load.expect("Windows says how much memory there is");
        assert!(first.processor.is_none() && first.total > 0.0, "one look has no share of the processor yet: {first:?}");

        // A look again at once, as when the page asks to watch for a second time: it is taken, and what was known of the processor stays.
        take_load(&mut meter, &mut load, due);
        assert_eq!(HERE.reads(), 2);
        assert_eq!(load.map(|now| now.processor), Some(None));

        // The watch ends in a pass that the clock made due: no look, what was shown goes, and the meter with its memory.
        watch_load(&mut meter, &mut load, false);
        take_load(&mut meter, &mut load, due);
        assert_eq!(HERE.reads(), 2);
        assert!(load.is_none() && meter.is_none());
        assert_eq!(HERE.meters(), 0, "nothing is held while nobody looks");
    }

    #[test]
    fn the_device_is_looked_for_every_twentieth_tick_together_with_the_slow_group() {
        assert_eq!(Due::after_tick(20, false, false), Due { slow: true, device: true, ..Due::default() });
        assert_eq!(Due::after_tick(40, false, false), Due { slow: true, device: true, ..Due::default() });
        assert!(!Due::after_tick(25, false, false).device);
    }

    #[test]
    fn the_clock_cycles_without_skipping() {
        let mut tick = 0;
        let (mut slow, mut device) = (0, 0);
        let mut seen = Vec::new();
        for _ in 0..100 {
            tick = next_tick(tick);
            seen.push(tick);
            let due = Due::after_tick(tick, false, false);
            slow += u32::from(due.slow);
            device += u32::from(due.device);
            // Only a timeout makes a tick due, so these are never set by the clock.
            assert!(!due.brightness && !due.media);
        }
        // 100 seconds: slow every 5 s, the device every 20 s.
        assert_eq!((slow, device), (20, 5));
        assert_eq!(&seen[..3], &[1, 2, 3]);
        assert_eq!(&seen[18..22], &[19, 20, 1, 2]);
        assert!(seen.iter().all(|tick| (1..=DEVICE_EVERY).contains(tick)));
    }

    #[test]
    fn the_first_pass_reads_everything_and_the_first_timeout_does_not_take_that_away() {
        assert!(Due::FIRST.slow && Due::FIRST.device && Due::FIRST.backlight() && Due::FIRST.media());
        // The first pass times out at once and counts one tick; it must keep what it owes.
        let after_first_timeout = Due::FIRST.or(Due::after_tick(next_tick(0), false, false));
        assert_eq!(after_first_timeout, Due::FIRST);
        // ... and so must a first pass that begins with a queued command.
        assert!(Due::FIRST.or(Due::for_command(&Command::ToggleMute)).slow);
    }

    #[test]
    fn a_command_makes_due_only_its_own_value() {
        let nothing = Due::default();
        // A slider drag, whatever tick it begins on, never asks for the slow group or the device.
        let app = || String::from("app");
        for command in [
            Command::SetVolume(0.5),
            Command::ToggleMute,
            Command::SetBrightness(0.5),
            Command::SetAppVolume(app(), 0.5),
            Command::MuteApp(app(), true),
            Command::KeepAwake(true),
            Command::KeepAwake(false),
            Command::Stop,
        ] {
            assert_eq!(Due::for_command(&command), nothing, "{command:?}");
        }
        for action in [MediaAction::Previous, MediaAction::Toggle, MediaAction::Next] {
            let due = Due::for_command(&Command::Media(action));
            assert_eq!(due, Due { media: true, ..nothing });
            assert!(due.media() && !due.backlight() && !due.slow);
        }
        // Opening the hub, and a radio that was switched, are the requests for the slow group. The output and the radios are
        // looked for as well: the hub names the one and has switches for the others.
        let refresh = Due::for_command(&Command::Refresh);
        assert_eq!(refresh, Due { slow: true, device: true, ..nothing });
        assert!(refresh.backlight() && refresh.media() && !refresh.sound);
        // Another output has another volume, and apps have their own on it.
        assert_eq!(Due::for_command(&Command::ChooseOutput(app())), Due { device: true, sound: true, ..nothing });
    }

    #[test]
    fn a_row_of_an_app_is_found_only_while_the_apps_are_shown() {
        let mut status = SystemStatus::default();
        assert!(row_of(&mut status, "a").is_none());
        let row = |id: &str| AppSound { id: id.into(), ..AppSound::default() };
        status.sound = Some(crate::model::SoundDetails { apps: vec![row("a"), row("b")], ..Default::default() });
        row_of(&mut status, "b").expect("it is there").level = 0.5;
        assert_eq!(status.sound.as_ref().map(|sound| (sound.apps[0].level, sound.apps[1].level)), Some((0.0, 0.5)));
        assert!(row_of(&mut status, "c").is_none());
    }

    #[test]
    fn what_is_due_adds_up() {
        let nothing = Due::default();
        assert!(!nothing.backlight() && !nothing.media());
        // The backlight alone, after a refused change: the slow group is not dragged in.
        let panel = Due { brightness: true, ..nothing };
        assert!(panel.backlight() && !panel.media() && !panel.slow);
        // A tick and a command in one pass keep both.
        let both = Due::after_tick(5, false, false).or(Due::for_command(&Command::Media(MediaAction::Toggle)));
        assert_eq!(both, Due { slow: true, media: true, ..nothing });
        assert_eq!(panel.or(nothing), panel);
        assert_eq!(nothing.or(nothing), nothing);
    }

    #[test]
    fn a_thread_that_does_not_end_is_left_after_the_wait() {
        let (release, held) = mpsc::channel::<()>();
        let stuck = thread::spawn(move || {
            let _ = held.recv();
        });
        let started = Instant::now();
        assert!(!finish_within(stuck, Duration::from_millis(100)));
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(100), "gave up after only {took:?}");
        assert!(took < Duration::from_secs(2), "kept waiting for {took:?}");
        // Let the thread go, so the test leaves nothing behind.
        let _ = release.send(());
    }

    #[test]
    fn a_thread_that_ends_in_time_is_joined() {
        assert!(finish_within(thread::spawn(|| {}), Duration::from_secs(5)));
        let slow = thread::spawn(|| thread::sleep(Duration::from_millis(60)));
        let started = Instant::now();
        assert!(finish_within(slow, Duration::from_secs(5)));
        assert!(started.elapsed() < Duration::from_secs(4), "waited out the whole time");
    }

    #[test]
    fn no_wait_still_takes_a_thread_that_has_ended() {
        let done = thread::spawn(|| {});
        while !done.is_finished() {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(finish_within(done, Duration::ZERO));
    }

    #[test]
    fn the_backlight_never_goes_below_the_floor() {
        assert_eq!(backlight_percent(0.0), Some(MIN_BACKLIGHT));
        assert_eq!(backlight_percent(0.03), Some(MIN_BACKLIGHT));
        assert_eq!(backlight_percent(-3.0), Some(MIN_BACKLIGHT));
        // The first level that is not held up by the floor.
        assert_eq!(backlight_percent(0.05), Some(5));
        assert_eq!(backlight_percent(0.06), Some(6));
    }

    #[test]
    fn the_backlight_takes_levels_in_percent() {
        assert_eq!(backlight_percent(0.5), Some(50));
        assert_eq!(backlight_percent(1.0), Some(100));
        assert_eq!(backlight_percent(7.5), Some(100));
        assert_eq!(backlight_percent(0.504), Some(50));
        assert_eq!(backlight_percent(0.506), Some(51));
    }

    #[test]
    fn the_backlight_is_not_set_from_what_is_not_a_number() {
        assert_eq!(backlight_percent(f32::NAN), None);
        assert_eq!(backlight_percent(f32::INFINITY), None);
        assert_eq!(backlight_percent(f32::NEG_INFINITY), None);
    }
}
