//! The sound of the computer: how loud it is, what it comes out of, and how loud each app is.
//!
//! Everything here is used from one thread, the one that watches the status, which has COM set up.

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, DigitalAudioDisplayDevice, ERole, EndpointFormFactor,
    Headphones, Headset, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, Speakers, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantToStringAlloc, PropVariantToUInt32};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR};

use crate::apps::{self, Identity};
use crate::model::{AppSound, OutputKind, SoundDetails, SoundOutput, VolumeStatus};
use crate::util::{from_wide, take_pwstr};

/// The `id` of the sounds that Windows itself makes, in the list of apps.
pub const WINDOWS_OWN: &str = "windows";

/// The most apps that are listed. Someone with more has a page of Windows' own for it.
const MOST_APPS: usize = 24;

/// Two digits are what is shown and more than can be heard, and a level that only trembles behind them is not a change.
fn tidy(level: f32) -> f32 {
    (level.clamp(0.0, 1.0) * 100.0).round() / 100.0
}

fn devices() -> Option<IMMDeviceEnumerator> {
    // SAFETY: a COM call on a thread that has set COM up.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
}

/// The output that is used for `role`.
fn default_for(devices: &IMMDeviceEnumerator, role: ERole) -> Option<IMMDevice> {
    // SAFETY: as above.
    unsafe { devices.GetDefaultAudioEndpoint(eRender, role) }.ok()
}

fn id_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: the text is ours to free, which `take_pwstr` does.
    unsafe { device.GetId().ok().map(|id| take_pwstr(id)) }.filter(|id| !id.is_empty())
}

// The volume of the computer --------------------------------------------------------------------

/// The volume of the output that is used, and which one that is.
#[derive(Default)]
pub struct Main {
    volume: Option<IAudioEndpointVolume>,
    output: Option<SoundOutput>,
}

impl Main {
    /// Finds the output that is used now: it changes when headphones are plugged in.
    pub fn refresh(&mut self) {
        let device = devices().and_then(|devices| default_for(&devices, eMultimedia));
        // SAFETY: COM calls on this thread, which has initialised COM.
        self.volume = device.as_ref().and_then(|device| unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.ok());
        self.output = device.as_ref().and_then(|device| described(device, true));
    }

    /// What sound comes out of, as `refresh` found it.
    pub fn output(&self) -> Option<&SoundOutput> {
        self.output.as_ref()
    }

    pub fn read(&mut self) -> VolumeStatus {
        if self.volume.is_none() {
            self.refresh();
        }
        let Some(volume) = &self.volume else {
            return VolumeStatus::default();
        };
        // SAFETY: as above.
        let read = unsafe { volume.GetMasterVolumeLevelScalar().and_then(|level| Ok((level, volume.GetMute()?.as_bool()))) };
        match read {
            Ok((level, muted)) => VolumeStatus { level: tidy(level), muted },
            Err(_) => {
                // The device went away; look again next time.
                *self = Main::default();
                VolumeStatus::default()
            }
        }
    }

    pub fn set_level(&mut self, level: f32) {
        if let Some(volume) = &self.volume {
            let level = level.clamp(0.0, 1.0);
            // SAFETY: as above. A null context means "no particular caller".
            unsafe {
                let _ = volume.SetMasterVolumeLevelScalar(level, std::ptr::null::<GUID>());
                // Moving the slider off zero is a request to hear something.
                if level > 0.0 && volume.GetMute().is_ok_and(|muted| muted.as_bool()) {
                    let _ = volume.SetMute(false, std::ptr::null::<GUID>());
                }
            }
        }
    }

    pub fn toggle_mute(&mut self) {
        if let Some(volume) = &self.volume {
            // SAFETY: as above.
            unsafe {
                if let Ok(muted) = volume.GetMute() {
                    let _ = volume.SetMute(!muted.as_bool(), std::ptr::null::<GUID>());
                }
            }
        }
    }
}

// The outputs -----------------------------------------------------------------------------------

// Declared here because the parts of the `windows` crate that hold them are not among the enabled ones.
/// What an output is: "Speakers".
const PKEY_DEVICE_DEVICE_DESC: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
/// What it is part of: the name of the sound card, or of the headphones someone has paired.
const PKEY_DEVICE_INTERFACE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };

fn kind_of(form: EndpointFormFactor) -> OutputKind {
    match form {
        f if f == Speakers => OutputKind::Speakers,
        f if f == Headphones || f == Headset => OutputKind::Headphones,
        f if f == DigitalAudioDisplayDevice => OutputKind::Screen,
        _ => OutputKind::Other,
    }
}

fn text_of(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    // SAFETY: COM calls with valid arguments; the text is ours to free, which `take_pwstr` does.
    let text = unsafe { store.GetValue(key).and_then(|value| PropVariantToStringAlloc(&value)).map(|text| take_pwstr(text)) };
    text.unwrap_or_default().trim().to_owned()
}

/// Pure: the two lines an output is shown with, from what it is and what it belongs to. One that Windows has no word for is
/// named after what it belongs to.
fn lines(what: String, belongs_to: String) -> (String, String) {
    if what.is_empty() || what == belongs_to { (belongs_to, String::new()) } else { (what, belongs_to) }
}

fn described(device: &IMMDevice, current: bool) -> Option<SoundOutput> {
    let id = id_of(device)?;
    // SAFETY: as above.
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
    let (name, device) = lines(text_of(&store, &PKEY_DEVICE_DEVICE_DESC), text_of(&store, &PKEY_DEVICE_INTERFACE_FRIENDLY_NAME));
    // SAFETY: as above.
    let form = unsafe { store.GetValue(&PKEY_AudioEndpoint_FormFactor).and_then(|value| PropVariantToUInt32(&value)) };
    let kind = form.map_or(OutputKind::Other, |form| kind_of(EndpointFormFactor(form as i32)));
    Some(SoundOutput { id, name, device, kind, current })
}

/// Every output that could be used now.
fn active(devices: &IMMDeviceEnumerator) -> Vec<IMMDevice> {
    // SAFETY: as above.
    unsafe {
        let Ok(list) = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return Vec::new() };
        (0..list.GetCount().unwrap_or(0)).filter_map(|at| list.Item(at).ok()).collect()
    }
}

/// How Windows' own sound settings choose an output. Microsoft does not describe it, and there is no described way. Programs that
/// switch outputs have used this one since Windows 7, so its order of calls is well known. Only the last one here is made; the
/// others hold its place.
#[allow(non_snake_case, dead_code)]
mod policy {
    use windows::Win32::Media::Audio::ERole;
    use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    pub const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self) -> HRESULT;
        fn GetDeviceFormat(&self) -> HRESULT;
        fn ResetDeviceFormat(&self) -> HRESULT;
        fn SetDeviceFormat(&self) -> HRESULT;
        fn GetProcessingPeriod(&self) -> HRESULT;
        fn SetProcessingPeriod(&self) -> HRESULT;
        fn GetShareMode(&self) -> HRESULT;
        fn SetShareMode(&self) -> HRESULT;
        fn GetPropertyValue(&self) -> HRESULT;
        fn SetPropertyValue(&self) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    }
}

/// None where this Windows does not have it.
fn chooser() -> Option<policy::IPolicyConfig> {
    // SAFETY: a COM call; the object is only had if it says that it has this very interface.
    unsafe { CoCreateInstance(&policy::CLIENT, None, CLSCTX_ALL) }.ok()
}

/// Whether an app can choose the output on this Windows. For the report.
pub fn can_choose() -> bool {
    chooser().is_some()
}

/// Pure: what the chosen output is to be used for. Windows keeps one for calls beside the one for everything else. It goes along
/// when both were the same, and stays when the person has given calls something of their own, such as a headset.
fn roles(main: Option<&str>, calls: Option<&str>) -> Vec<ERole> {
    let mut roles = vec![eConsole, eMultimedia];
    if calls.is_none() || calls == main {
        roles.push(eCommunications);
    }
    roles
}

/// Makes sound come out of the output with this id. True if it does now. For a person's choice only.
pub fn choose(id: &str) -> bool {
    let Some(devices) = devices() else { return false };
    let used_for = |role| default_for(&devices, role).as_ref().and_then(id_of);
    let main = used_for(eMultimedia);
    if main.as_deref() == Some(id) {
        return true;
    }
    // A page names it, so it must be one of those there are.
    if !active(&devices).iter().any(|device| id_of(device).as_deref() == Some(id)) {
        log::debug!("sound: the output that was chosen is not there any more");
        return false;
    }
    let Some(chooser) = chooser() else {
        log::warn!("sound: this Windows has no way for an app to choose the output");
        return false;
    };
    let wanted = HSTRING::from(id);
    for role in roles(main.as_deref(), used_for(eCommunications).as_deref()) {
        // SAFETY: the text outlives the call, and the object has said that it has this interface.
        let done = unsafe { chooser.SetDefaultEndpoint(PCWSTR(wanted.as_ptr()), role) };
        if done.is_err() {
            log::warn!("sound: Windows did not take the output for role {}: {done:?}", role.0);
        }
    }
    // What it answered is not taken for what it did.
    used_for(eMultimedia).as_deref() == Some(id)
}

// Whose sound it is ------------------------------------------------------------------------------

/// The program of Microsoft's web engine. An app that draws itself with it makes its sound in there.
const ENGINE: &str = "msedgewebview2.exe";

fn is_engine(program: &str) -> bool {
    program.rsplit(['\\', '/']).next().is_some_and(|file| file.eq_ignore_ascii_case(ENGINE))
}

/// A process of the computer and the one that started it.
#[derive(Clone, Copy, Debug)]
struct Process {
    id: u32,
    parent: u32,
    engine: bool,
}

/// How far back the app behind the web engine is looked for. It is two steps: the engine's sound, the engine, the app.
const MOST_STEPS: usize = 6;

/// Pure: the process of the app that a process of the web engine works for, or the engine's own if that cannot be told.
fn behind(processes: &[Process], id: u32) -> u32 {
    let mut at = id;
    for _ in 0..MOST_STEPS {
        match processes.iter().find(|process| process.id == at) {
            Some(process) if process.engine => at = process.parent,
            Some(process) => return process.id,
            None => break,
        }
    }
    id
}

/// `PROCESSENTRY32W`. It and the three calls are declared here because the part of the `windows` crate that holds them is not one
/// of the enabled ones.
#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    id: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    file: [u16; 260],
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<ProcessEntry>() == 568);

windows::core::link!("kernel32.dll" "system" fn CreateToolhelp32Snapshot(what: u32, process: u32) -> HANDLE);
windows::core::link!("kernel32.dll" "system" fn Process32FirstW(list: HANDLE, entry: *mut ProcessEntry) -> BOOL);
windows::core::link!("kernel32.dll" "system" fn Process32NextW(list: HANDLE, entry: *mut ProcessEntry) -> BOOL);

fn processes() -> Vec<Process> {
    const PROCESSES: u32 = 2;
    let mut found = Vec::new();
    // SAFETY: the list is checked and closed; the entry is valid for the calls and says how large it is.
    unsafe {
        let list = CreateToolhelp32Snapshot(PROCESSES, 0);
        if list.is_invalid() {
            return found;
        }
        let mut entry: ProcessEntry = std::mem::zeroed();
        entry.size = size_of::<ProcessEntry>() as u32;
        let mut more = Process32FirstW(list, &mut entry);
        while more.as_bool() {
            found.push(Process { id: entry.id, parent: entry.parent, engine: is_engine(&from_wide(&entry.file)) });
            more = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
    }
    found
}

/// Which app each process with sound belongs to, worked out once for one look at them all.
#[derive(Default)]
struct Owners {
    known: HashMap<u32, Identity>,
    /// Asked for only when the web engine is among those with sound.
    processes: Option<Vec<Process>>,
}

impl Owners {
    fn of(&mut self, process: u32) -> &Identity {
        let processes = &mut self.processes;
        self.known.entry(process).or_insert_with(|| {
            let own = apps::identify_process(process);
            if !own.exe.as_deref().is_some_and(is_engine) {
                return own;
            }
            match behind(processes.get_or_insert_with(self::processes), process) {
                app if app == process => own,
                app => apps::identify_process(app),
            }
        })
    }
}

// The apps --------------------------------------------------------------------------------------

/// The sound of one process on one output, as far as it matters here.
#[derive(Clone, Debug, PartialEq)]
struct Voice {
    app: String,
    level: f32,
    muted: bool,
    playing: bool,
    /// It is on the output that is used.
    here: bool,
}

/// Pure: the apps, from the sound of all processes on all outputs. Many an app has more than one. The level that is shown is the
/// one of what plays, and on the output that is used rather than on another: that is the one the person hears. An app that
/// has no name is left out.
fn by_app(voices: &[Voice], name: impl Fn(&str) -> Option<String>) -> Vec<AppSound> {
    let mut ids: Vec<&str> = voices.iter().map(|voice| voice.app.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut apps: Vec<AppSound> = ids
        .into_iter()
        .filter_map(|id| {
            let own = || voices.iter().filter(|voice| voice.app == id);
            let heard = own().max_by_key(|voice| (voice.playing, voice.here, !voice.muted))?;
            let name = if id == WINDOWS_OWN { String::new() } else { name(id)? };
            Some(AppSound { id: id.to_owned(), name, level: heard.level, muted: own().all(|voice| voice.muted), playing: heard.playing })
        })
        .collect();
    // By name, and the sounds of Windows at the end.
    apps.sort_by_key(|app| (app.id == WINDOWS_OWN, app.name.to_lowercase()));
    apps.truncate(MOST_APPS);
    apps
}

/// The sound of one process on one output.
struct Session {
    /// None: Windows' own.
    process: Option<u32>,
    control: IAudioSessionControl2,
    volume: ISimpleAudioVolume,
}

/// What has sound on an output, without what has ended.
fn sessions(device: &IMMDevice) -> Vec<Session> {
    // SAFETY: COM calls on a thread that has set COM up; the objects stay on it.
    unsafe {
        let Ok(list) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|manager| manager.GetSessionEnumerator()) else {
            return Vec::new();
        };
        (0..list.GetCount().unwrap_or(0))
            .filter_map(|at| {
                let control: IAudioSessionControl2 = list.GetSession(at).ok()?.cast().ok()?;
                if control.GetState().ok()? == AudioSessionStateExpired {
                    return None;
                }
                let process = if control.IsSystemSoundsSession() == S_OK { None } else { Some(control.GetProcessId().ok()?) };
                Some(Session { process, volume: control.cast().ok()?, control })
            })
            .collect()
    }
}

/// The app that a session belongs to, by its id.
fn owner(session: &Session, owners: &mut Owners) -> String {
    session.process.map_or_else(|| WINDOWS_OWN.to_owned(), |process| owners.of(process).id.clone())
}

/// The volume of the apps, and what is kept between two looks at them.
#[derive(Default)]
pub struct Mixer {
    /// The name of an app, by its id. It is read from the app's file, so not at every look.
    names: HashMap<String, Option<String>>,
    /// The app whose volume was set last, and what it was set on: a slider sets it twenty times a second.
    last: Option<(String, Vec<ISimpleAudioVolume>)>,
}

/// More names than this are not kept.
const MOST_NAMES: usize = 128;

impl Mixer {
    /// The outputs, and the apps that have sound on any of them.
    pub fn details(&mut self) -> SoundDetails {
        self.last = None;
        let Some(devices) = devices() else { return SoundDetails::default() };
        let used = default_for(&devices, eMultimedia).as_ref().and_then(id_of);
        let (mut outputs, mut voices, mut owners) = (Vec::new(), Vec::new(), Owners::default());
        for device in active(&devices) {
            let Some(output) = id_of(&device).and_then(|id| described(&device, used.as_deref() == Some(id.as_str()))) else { continue };
            for session in sessions(&device) {
                // SAFETY: COM calls on the thread that got the objects.
                let read = unsafe {
                    session.volume.GetMasterVolume().and_then(|level| Ok((level, session.volume.GetMute()?, session.control.GetState()?)))
                };
                let Ok((level, muted, state)) = read else { continue };
                let app = owner(&session, &mut owners);
                voices.push(Voice { app, level: tidy(level), muted: muted.as_bool(), playing: state == AudioSessionStateActive, here: output.current });
            }
            outputs.push(output);
        }
        if self.names.len() > MOST_NAMES {
            self.names.clear();
        }
        for app in owners.known.values() {
            self.names.entry(app.id.clone()).or_insert_with(|| apps::display_name(app.aumid.as_deref(), app.exe.as_deref()));
        }
        SoundDetails { outputs, apps: by_app(&voices, |id| self.names.get(id).cloned().flatten()) }
    }

    /// Nobody looks at the apps any longer: what is held of the sound of one of them goes.
    pub fn let_go(&mut self) {
        self.last = None;
    }

    /// Everything that the app with this id has sound on.
    fn volumes(&mut self, app: &str) -> &[ISimpleAudioVolume] {
        if self.last.as_ref().is_none_or(|(id, _)| id != app) {
            let mut owners = Owners::default();
            let all = devices().map(|devices| active(&devices)).unwrap_or_default();
            let own = all.iter().flat_map(sessions).filter(|session| owner(session, &mut owners) == app).map(|session| session.volume).collect();
            self.last = Some((app.to_owned(), own));
        }
        self.last.as_ref().map_or(&[], |(_, volumes)| volumes)
    }

    /// Sets how loud an app is.
    pub fn set_level(&mut self, app: &str, level: f32) {
        if !level.is_finite() {
            return;
        }
        let level = level.clamp(0.0, 1.0);
        for volume in self.volumes(app) {
            // SAFETY: COM calls on the thread that got the objects. A null context means "no particular caller".
            unsafe {
                let _ = volume.SetMasterVolume(level, std::ptr::null::<GUID>());
                // As with the volume of the computer: off zero is a request to hear something.
                if level > 0.0 && volume.GetMute().is_ok_and(|muted| muted.as_bool()) {
                    let _ = volume.SetMute(false, std::ptr::null::<GUID>());
                }
            }
        }
    }

    pub fn set_muted(&mut self, app: &str, muted: bool) {
        for volume in self.volumes(app) {
            // SAFETY: as above.
            let _ = unsafe { volume.SetMute(muted, std::ptr::null::<GUID>()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(app: &str, level: f32) -> Voice {
        Voice { app: app.into(), level, muted: false, playing: false, here: true }
    }

    fn named(id: &str) -> Option<String> {
        (!id.starts_with("pid:")).then(|| format!("Name of {id}"))
    }

    #[test]
    fn a_level_is_shown_in_whole_percent_and_never_outside_what_there_is() {
        assert_eq!([tidy(0.0), tidy(0.504), tidy(0.506), tidy(1.0), tidy(1.7), tidy(-0.2)], [0.0, 0.5, 0.51, 1.0, 1.0, 0.0]);
    }

    #[test]
    fn an_output_is_named_by_what_it_is_and_what_it_belongs_to() {
        let two = |a: &str, b: &str| lines(a.into(), b.into());
        assert_eq!(two("Headphones", "Red Buds"), ("Headphones".into(), "Red Buds".into()));
        assert_eq!(two("", "Red Buds"), ("Red Buds".into(), String::new()));
        assert_eq!(two("Red Buds", "Red Buds"), ("Red Buds".into(), String::new()), "not said twice");
    }

    #[test]
    fn what_an_output_is_decides_its_symbol() {
        assert_eq!(kind_of(Speakers), OutputKind::Speakers);
        assert_eq!(kind_of(Headphones), OutputKind::Headphones);
        assert_eq!(kind_of(Headset), OutputKind::Headphones);
        assert_eq!(kind_of(DigitalAudioDisplayDevice), OutputKind::Screen);
        for other in [0, 2, 8, 10, 99, -1] {
            assert_eq!(kind_of(EndpointFormFactor(other)), OutputKind::Other, "{other}");
        }
    }

    #[test]
    fn calls_go_along_unless_they_were_given_an_output_of_their_own() {
        let all = vec![eConsole, eMultimedia, eCommunications];
        assert_eq!(roles(Some("speakers"), Some("speakers")), all);
        assert_eq!(roles(Some("speakers"), None), all);
        assert_eq!(roles(None, None), all);
        assert_eq!(roles(Some("speakers"), Some("headset")), vec![eConsole, eMultimedia]);
        assert_eq!(roles(None, Some("headset")), vec![eConsole, eMultimedia]);
    }

    #[test]
    fn the_app_behind_the_web_engine_is_the_one_that_started_it() {
        let process = |id, parent, engine| Process { id, parent, engine };
        // The app 10 started the engine 20, which started its sound 21. The browser 30 has a sound of its own, 31.
        let all = [process(10, 1, false), process(20, 10, true), process(21, 20, true), process(30, 1, false), process(31, 30, false)];
        assert_eq!(behind(&all, 21), 10);
        assert_eq!(behind(&all, 20), 10);
        assert_eq!(behind(&all, 31), 31, "not the engine: it is what it is");
        // The app is gone, or is not among them, or the engine goes round in a circle: the engine's own process it is.
        assert_eq!(behind(&all[1..], 21), 21);
        assert_eq!(behind(&all, 99), 99);
        assert_eq!(behind(&[process(5, 6, true), process(6, 5, true)], 5), 5);
    }

    #[test]
    fn the_web_engine_is_known_by_its_file() {
        assert!(is_engine(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\1.2.3\msedgewebview2.exe"));
        assert!(is_engine("MsEdgeWebView2.EXE"));
        assert!(!is_engine(r"C:\msedgewebview2.exe\other.exe"));
        assert!(!is_engine("msedge.exe"));
        assert!(!is_engine(""));
    }

    #[test]
    fn an_app_with_more_than_one_sound_is_one_row_with_the_level_that_is_heard() {
        // The browser: a quiet one that plays on the speakers, a loud one that rests, and a loud one on the headset for calls.
        let voices = [
            voice("browser", 1.0),
            Voice { playing: true, ..voice("browser", 0.3) },
            Voice { playing: true, here: false, ..voice("browser", 0.9) },
            voice("Notes", 0.5),
        ];
        let apps = by_app(&voices, named);
        assert_eq!(apps.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(), ["browser", "Notes"]);
        assert_eq!((apps[0].level, apps[0].playing, apps[0].muted), (0.3, true, false));
        assert_eq!((apps[1].level, apps[1].playing, apps[1].name.as_str()), (0.5, false, "Name of Notes"));
    }

    #[test]
    fn an_app_is_muted_when_nothing_of_it_can_be_heard() {
        let quiet = |app| Voice { muted: true, ..voice(app, 0.4) };
        assert!(by_app(&[quiet("a"), quiet("a")], named)[0].muted);
        let half = by_app(&[quiet("a"), voice("a", 0.8)], named);
        assert_eq!((half[0].muted, half[0].level), (false, 0.8), "and the one that is heard is the one shown");
    }

    #[test]
    fn the_rows_are_by_name_with_windows_at_the_end_and_without_the_nameless() {
        let voices = [voice(WINDOWS_OWN, 1.0), voice("zebra", 1.0), voice("pid:77", 1.0), voice("Apple", 1.0), voice("banana", 1.0)];
        let apps = by_app(&voices, |id| named(id).map(|_| id.to_owned()));
        assert_eq!(apps.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(), ["Apple", "banana", "zebra", WINDOWS_OWN]);
        assert_eq!(apps[3].name, "", "the page has the words for it");
        assert!(by_app(&[], named).is_empty());
    }

    #[test]
    fn no_more_apps_are_listed_than_a_page_can_hold() {
        let voices: Vec<Voice> = (0..60).map(|at| voice(&format!("app {at:02}"), 1.0)).collect();
        assert_eq!(by_app(&voices, named).len(), MOST_APPS);
    }

    #[test]
    fn a_level_that_is_not_a_number_sets_nothing() {
        // Nothing is looked for either: there is no COM on this thread, and `last` would say so.
        let mut mixer = Mixer::default();
        mixer.set_level("app", f32::NAN);
        mixer.set_level("app", f32::INFINITY);
        assert!(mixer.last.is_none());
    }

    /// Reads what this computer has. It changes nothing and prints no name.
    #[test]
    #[ignore = "asks Windows about this computer's sound"]
    fn live_the_outputs_and_the_apps_can_be_read() {
        use std::time::Instant;
        let _com = crate::com::ComGuard::multithreaded();
        let mut main = Main::default();
        let started = Instant::now();
        main.refresh();
        let output = main.output().cloned();
        println!("the output that is used: {} ms, there is one: {}, kind {:?}", started.elapsed().as_millis(), output.is_some(), output.as_ref().map(|o| o.kind));
        println!("volume read: {}", main.read().level > 0.0);
        let mut mixer = Mixer::default();
        for round in 0..3 {
            let started = Instant::now();
            let details = mixer.details();
            println!(
                "round {round}: {} outputs ({} used), kinds {:?}, with a name {}, {} apps ({} playing, {} of Windows) in {} ms",
                details.outputs.len(),
                details.outputs.iter().filter(|o| o.current).count(),
                details.outputs.iter().map(|o| o.kind).collect::<Vec<_>>(),
                details.outputs.iter().filter(|o| !o.name.is_empty()).count(),
                details.apps.len(),
                details.apps.iter().filter(|a| a.playing).count(),
                details.apps.iter().filter(|a| a.id == WINDOWS_OWN).count(),
                started.elapsed().as_millis()
            );
            assert_eq!(details.outputs.iter().find(|o| o.current).map(|o| &o.id), output.as_ref().map(|o| &o.id));
        }
        let started = Instant::now();
        let all = processes();
        println!("{} processes, {} of the web engine, in {} ms", all.len(), all.iter().filter(|p| p.engine).count(), started.elapsed().as_millis());
        assert!(all.iter().any(|p| p.id == std::process::id()), "this test is one of them");
        let hosts: std::collections::BTreeSet<u32> = all.iter().filter(|p| p.engine).map(|p| behind(&all, p.id)).collect();
        println!("they work for {} apps, {} of them the engine itself", hosts.len(), hosts.iter().filter(|id| all.iter().any(|p| p.id == **id && p.engine)).count());
    }

    /// Only that this Windows has the object, with the interface that is expected of it. It chooses nothing.
    #[test]
    #[ignore = "asks Windows for one of its own objects"]
    fn live_there_is_a_way_to_choose_an_output() {
        let _com = crate::com::ComGuard::multithreaded();
        assert!(chooser().is_some());
    }
}
