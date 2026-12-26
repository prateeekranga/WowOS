//! The look Windows is set to: light or dark, the accent colour, and the two accessibility
//! switches that ask for less transparency and less motion.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, GetUserDefaultLocaleName, GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, LOCALE_IFIRSTDAYOFWEEK, LOCALE_ITIME, LOCALE_RETURN_NUMBER,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageTimeoutW,
    SystemParametersInfoW, WM_SETTINGCHANGE,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::model::{Appearance, Region, Scheme};
use crate::util::from_wide;

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const DWM: PCWSTR = w!(r"Software\Microsoft\Windows\DWM");
const ACCESSIBILITY: PCWSTR = w!(r"Software\Microsoft\Accessibility");

fn read_dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the output buffer is a u32 and the size passed says so.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast::<c_void>()), Some(&mut size))
    };
    (status == ERROR_SUCCESS).then_some(value)
}

fn write_dword(key: PCWSTR, name: PCWSTR, value: u32) -> bool {
    // SAFETY: the input buffer is a u32 and the size passed says so.
    let status = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some((&value as *const u32).cast::<c_void>()), size_of::<u32>() as u32)
    };
    status == ERROR_SUCCESS
}

/// The accent colour is stored as alpha, blue, green, red.
pub(crate) fn accent_hex(abgr: u32) -> String {
    format!("#{:02x}{:02x}{:02x}", abgr & 0xFF, (abgr >> 8) & 0xFF, (abgr >> 16) & 0xFF)
}

/// The text size from the number Windows keeps for it, which is in percent. Windows offers 100 to 225, and
/// writes nothing until it is changed.
pub(crate) fn text_scale_from(percent: Option<u32>) -> f64 {
    f64::from(percent.unwrap_or(100).clamp(100, 225)) / 100.0
}

/// How much larger than usual the person has Windows show text (Settings, Accessibility, Text size). The web
/// engine enlarges pages by it, so the windows they are in have to be larger by as much.
pub fn text_scale() -> f64 {
    text_scale_from(read_dword(ACCESSIBILITY, w!("TextScaleFactor")))
}

/// Longest locale name Windows gives, with its terminating zero (`LOCALE_NAME_MAX_LENGTH`).
const LOCALE_NAME_MAX_LENGTH: usize = 85;

/// Windows counts Monday as 0 and Sunday as 6; the interface counts Sunday as 0. `None` for a
/// number outside 0 to 6, which Windows never gives.
pub(crate) fn first_day(windows: u32) -> Option<u8> {
    (windows <= 6).then(|| ((windows + 1) % 7) as u8)
}

/// A language tag from a Windows locale name. Some names carry a sort order after an underscore
/// (`es-ES_tradnl`, `de-DE_phoneb`), which is not part of a language tag and which the browser's
/// `Intl` refuses; that part is dropped. Empty when what is left cannot be a tag: only letters,
/// digits and single hyphens between them, as `Intl` would take it.
pub(crate) fn tag_of(name: &str) -> &str {
    let tag = name.split('_').next().unwrap_or_default().trim();
    let plain = !tag.is_empty()
        && tag.len() <= 35
        && tag.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()));
    if plain { tag } else { "" }
}

/// The regional format from what Windows says: the locale name and the two numbers (each `None`
/// when the call failed). Whatever cannot be used falls back: an empty locale, Monday, 12 hours.
pub(crate) fn region_from(name: &str, first_day_number: Option<u32>, time_format: Option<u32>) -> Region {
    let fallback = Region::default();
    Region {
        locale: tag_of(name).to_owned(),
        first_day: first_day_number.and_then(first_day).unwrap_or(fallback.first_day),
        // `LOCALE_ITIME` is 0 for a 12-hour clock and 1 for a 24-hour one.
        hour24: time_format == Some(1),
    }
}

/// A number from the person's regional settings for the locale `name` (zero-terminated).
fn locale_number(name: &[u16], what: u32) -> Option<u32> {
    // A number comes back as a DWORD, which takes two of the 16-bit characters asked for.
    let mut out = [0u16; 2];
    // SAFETY: `name` is the zero-terminated name Windows gave; `out` is the two characters this
    // kind of answer needs, and its length is passed with it.
    let written = unsafe { GetLocaleInfoEx(PCWSTR(name.as_ptr()), what | LOCALE_RETURN_NUMBER, Some(&mut out)) };
    (written > 0).then(|| u32::from(out[0]) | (u32::from(out[1]) << 16))
}

/// The language that Windows speaks to the signed-in person ("en-US"). Empty when it cannot be told.
pub fn interface_language() -> String {
    let mut name = [0u16; LOCALE_NAME_MAX_LENGTH];
    // SAFETY: the buffer is sized for the call, which writes a zero-terminated name, or nothing when it fails.
    unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES) };
    from_wide(&name)
}

/// How the signed-in person's Windows writes dates and times. Read every time the look is read,
/// so a change in Settings shows without a restart (if Windows tells a running program).
fn region() -> Region {
    let mut name = [0u16; LOCALE_NAME_MAX_LENGTH];
    // SAFETY: the buffer is sized for the call, which writes a zero-terminated name and returns its
    // length with the zero, or 0 when it fails.
    let length = unsafe { GetUserDefaultLocaleName(&mut name) };
    if length <= 1 {
        return Region::default();
    }
    region_from(&from_wide(&name), locale_number(&name, LOCALE_IFIRSTDAYOFWEEK), locale_number(&name, LOCALE_ITIME))
}

pub fn read() -> Appearance {
    let defaults = Appearance::default();
    let light = read_dword(PERSONALIZE, w!("AppsUseLightTheme")).unwrap_or(0) != 0;
    let transparency = read_dword(PERSONALIZE, w!("EnableTransparency")).unwrap_or(1) != 0;
    let mut animations = BOOL(1);
    // SAFETY: the output is a BOOL, which is what this setting writes.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations as *mut BOOL).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let accent = read_dword(DWM, w!("AccentColor")).map(accent_hex).unwrap_or(defaults.accent);
    let reduce_motion = !animations.as_bool();
    // What Windows says, and so the same twice: `Appearance::in_force` makes what is in force of it and of what the person chose.
    Appearance {
        theme: if light { Scheme::Light } else { Scheme::Dark },
        accent: accent.clone(),
        reduce_transparency: !transparency,
        reduce_motion,
        region: region(),
        windows_accent: accent,
        windows_reduce_motion: reduce_motion,
        wallpaper_accent: None,
    }
}

/// Switches Windows and its apps between light and dark, as the Settings app does.
pub fn set_theme(theme: Scheme) -> bool {
    let light = u32::from(theme == Scheme::Light);
    let done = write_dword(PERSONALIZE, w!("AppsUseLightTheme"), light) & write_dword(PERSONALIZE, w!("SystemUsesLightTheme"), light);
    // Tell running programs; without this they keep their old colours until restarted.
    let what = HSTRING::from("ImmersiveColorSet");
    // SAFETY: the string outlives the call, which gives up on programs that do not answer.
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_size_is_a_percentage_within_what_windows_offers() {
        assert_eq!(text_scale_from(None), 1.0, "never changed");
        assert_eq!(text_scale_from(Some(100)), 1.0);
        assert_eq!(text_scale_from(Some(150)), 1.5);
        assert_eq!(text_scale_from(Some(225)), 2.25);
        // Numbers that Windows never writes must not make everything tiny or huge.
        assert_eq!(text_scale_from(Some(0)), 1.0);
        assert_eq!(text_scale_from(Some(u32::MAX)), 2.25);
        assert!((1.0..=2.25).contains(&text_scale()));
    }

    #[test]
    fn accent_is_reordered_to_red_green_blue() {
        assert_eq!(accent_hex(0xFF_D4_78_00), "#0078d4");
        assert_eq!(accent_hex(0x00_01_02_03), "#030201");
    }

    #[test]
    fn the_first_day_counts_from_sunday_not_from_monday() {
        // Windows: Monday 0 .. Sunday 6. Interface: Sunday 0 .. Saturday 6.
        assert_eq!(first_day(0), Some(1));
        assert_eq!(first_day(1), Some(2));
        assert_eq!(first_day(5), Some(6));
        assert_eq!(first_day(6), Some(0));
        // Anything else is not a day, and must not overflow on the way to saying so.
        assert_eq!(first_day(7), None);
        assert_eq!(first_day(u32::MAX), None);
    }

    #[test]
    fn a_sort_order_is_not_part_of_a_language_tag() {
        assert_eq!(tag_of("es-ES_tradnl"), "es-ES");
        assert_eq!(tag_of("de-DE_phoneb"), "de-DE");
        assert_eq!(tag_of("zh-CN_stroke"), "zh-CN");
        assert_eq!(tag_of("en-GB"), "en-GB");
        assert_eq!(tag_of("sr-Cyrl-RS"), "sr-Cyrl-RS");
        assert_eq!(tag_of("fr"), "fr");
    }

    #[test]
    fn a_name_that_cannot_be_a_tag_is_empty() {
        for name in ["", " ", "_tradnl", "-", "en-", "-GB", "en--GB", "en GB", "en/GB", "\u{e9}n-FR", "en-GB\0", &"x".repeat(80)] {
            assert_eq!(tag_of(name), "", "{name:?}");
        }
    }

    #[test]
    fn the_region_takes_what_windows_says_and_falls_back_on_what_it_does_not() {
        let british = region_from("en-GB_tradnl", Some(0), Some(1));
        assert_eq!(british, Region { locale: "en-GB".into(), first_day: 1, hour24: true });
        let american = region_from("en-US", Some(6), Some(0));
        assert_eq!(american, Region { locale: "en-US".into(), first_day: 0, hour24: false });
        // Calls that failed, and a number that is not a day.
        let unknown = region_from("de-DE", None, None);
        assert_eq!(unknown, Region { locale: "de-DE".into(), first_day: 1, hour24: false });
        assert_eq!(region_from("de-DE", Some(9), Some(7)), unknown);
        // Nothing usable at all is the default: no locale, so the interface uses its own.
        assert_eq!(region_from("", None, None), Region::default());
        assert_eq!(region_from("nonsense name", Some(3), Some(1)).locale, "");
    }

    #[test]
    fn this_computers_language_has_a_name() {
        let name = interface_language();
        assert!(name.len() >= 2 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{name:?}");
    }

    #[test]
    fn this_computers_region_reads_without_failing_and_is_a_usable_tag_or_empty() {
        // Reads only. Whatever this machine is set to, the answer must be one the interface can use.
        let region = region();
        assert!(region.first_day <= 6);
        assert_eq!(tag_of(&region.locale), region.locale);
    }
}
