//! What a reset, a ready-made style or a loaded settings file changed, and taking it back.
//!
//! The journal keeps, for each setting that one of them really changed, what it was and what it was made. It lies beside the settings in
//! the file (`Settings::undo`), so it is still there after a restart. Taking it back puts a setting as it was only while it still has the
//! value the journal gave it: a setting that was changed by hand since stays as it is. Only the last of these can be taken back, except that
//! styles that are tried one after the other count as one, and taking them back goes to before the first.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Settings;
use crate::settings;

/// The most settings one reset may name. Far more than there are; the limit is only there so that a page cannot make the
/// core work through a list of any length.
pub const MOST_RESETS: usize = 256;

/// What made the changes that can be taken back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// "Reset this page": settings put at their usual values.
    Reset,
    /// A ready-made style, which sets a few dozen settings at once (`change_settings` with `undo: 'style'`).
    Style,
    /// A settings file that the person loaded.
    File,
}

impl What {
    /// The word a page says for it in `change_settings`'s `undo`.
    pub fn of_word(word: &str) -> Option<What> {
        match word {
            "style" => Some(What::Style),
            _ => None,
        }
    }
}

/// One setting that a reset changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Its name, as in the table: `dock.size`.
    pub name: String,
    /// What it was, as it stands in the settings.
    pub was: Value,
    /// What the reset made it.
    pub became: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Journal {
    pub what: What,
    pub steps: Vec<Step>,
}

impl Journal {
    /// The names of the settings that taking it back may put back, in the order they were changed.
    pub fn names(&self) -> Vec<String> {
        self.steps.iter().map(|step| step.name.clone()).collect()
    }
}

/// Reads a journal from a file entry by entry: a step that cannot be read loses only itself. None when there is nothing readable.
pub fn read(value: &Value) -> Option<Journal> {
    let what = serde_json::from_value(value.get("what")?.clone()).ok()?;
    let steps = value.get("steps")?.as_array()?.iter().filter_map(|step| serde_json::from_value(step.clone()).ok()).collect();
    Some(Journal { what, steps })
}

/// Leaves in the journal only what can be put back: a setting that has a name in the table and is one that a reset changes, each once.
/// A journal that is left with nothing is none. A file that was written by hand cannot make taking it back reach the pins or
/// the list of what starts at sign-in.
pub fn tidy(journal: &mut Option<Journal>) {
    let Some(held) = journal else { return };
    let table = settings::table();
    let mut seen = HashSet::new();
    held.steps.retain(|step| table.get(&step.name).is_some_and(|entry| entry.reset) && seen.insert(step.name.clone()));
    if held.steps.is_empty() {
        *journal = None;
    }
}

/// Puts the settings in `names` at their usual values, and keeps in the journal what each was, so that it can be taken back.
///
/// All or nothing: a name that is not in the table, or is marked so that a reset leaves it alone, refuses the whole. A reset that
/// changes nothing leaves the settings and what could be taken back as they were. A name twice counts once.
pub fn reset(settings: &mut Settings, names: &[String]) -> Result<(), String> {
    if names.is_empty() || names.len() > MOST_RESETS {
        return Err(format!("a reset names 1 to {MOST_RESETS} settings, not {}", names.len()));
    }
    let table = settings::table();
    for name in names {
        let entry = table.get(name).ok_or_else(|| format!("no setting named {name}"))?;
        if !entry.reset {
            return Err(format!("{name} is not put back by a reset"));
        }
    }
    let usual = Settings::default();
    let mut trial = settings.clone();
    let mut steps = Vec::new();
    let mut seen = HashSet::new();
    for name in names.iter().filter(|name| seen.insert(name.as_str())) {
        let (Some(was), Some(usually)) = (settings::value_of(&trial, name), settings::value_of(&usual, name)) else { continue };
        if was == usually {
            continue;
        }
        settings::apply(&mut trial, name, usually)?;
        let became = settings::value_of(&trial, name).unwrap_or(Value::Null);
        steps.push(Step { name: name.clone(), was, became });
    }
    if !steps.is_empty() {
        trial.undo = Some(Journal { what: What::Reset, steps });
        *settings = trial;
    }
    Ok(())
}

/// Keeps in the journal what the change of `names` made of the settings, so that it can be taken back: `before` is the settings as they were,
/// `after` as the change has made them. A name that the table does not have, or that a reset leaves alone, is not kept: no journal can reach
/// the pins or what starts at sign-in. A change that made nothing different leaves the journal that was there as it was.
///
/// Styles that are tried one after the other keep the first earlier value of each setting: a second style takes the place of the first, and
/// taking it back goes to what there was before the first. Anything else takes the place of the journal that was.
pub fn record(before: &Settings, after: &mut Settings, what: What, names: &[String]) {
    let table = settings::table();
    let mut seen = HashSet::new();
    let made: Vec<Step> = names
        .iter()
        .filter(|name| table.get(name).is_some_and(|entry| entry.reset) && seen.insert(name.as_str()))
        .filter_map(|name| {
            let (was, became) = (settings::value_of(before, name)?, settings::value_of(after, name)?);
            Some(Step { name: name.clone(), was, became })
        })
        .collect();
    if made.iter().all(|step| step.was == step.became) {
        return;
    }
    let mut steps = match &before.undo {
        Some(held) if what == What::Style && held.what == What::Style => held.steps.clone(),
        _ => Vec::new(),
    };
    for step in made {
        match steps.iter_mut().find(|held| held.name == step.name) {
            Some(held) => held.became = step.became,
            None => steps.push(step),
        }
    }
    // A setting that is back at what it was before the first style has nothing to be taken back.
    steps.retain(|step| step.was != step.became);
    after.undo = (!steps.is_empty()).then_some(Journal { what, steps });
}

/// Puts back what the last journal recorded, for each setting that still has the value the reset gave it, and forgets the journal.
/// With nothing to take back nothing happens.
pub fn undo(settings: &mut Settings) {
    let Some(journal) = settings.undo.take() else { return };
    for step in journal.steps {
        if settings::value_of(settings, &step.name).as_ref() == Some(&step.became) {
            // A value that the settings now refuse, as a file written by hand could hold, is left out: the rest still goes back.
            let _ = settings::apply(settings, &step.name, step.was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_reset_puts_the_usual_values_and_keeps_what_they_were() {
        let mut s = Settings::default();
        s.dock.size = 72;
        s.dock.magnify = false;
        s.bar.clock_24h = Some(true);
        s.search.web_engine = crate::model::WebEngine::Google;
        reset(&mut s, &names(&["dock.size", "bar.clock24h", "dock.previews", "search.webEngine"])).unwrap();
        assert_eq!((s.dock.size, s.bar.clock_24h, s.search.web_engine), (48, None, crate::model::WebEngine::Bing));
        assert!(!s.dock.magnify, "what was not named stays");
        let journal = s.undo.clone().unwrap();
        assert_eq!(journal.what, What::Reset);
        // `dock.previews` was at its usual value and is not in it; the order is the one of the request.
        assert_eq!(journal.names(), ["dock.size", "bar.clock24h", "search.webEngine"]);
        assert_eq!(journal.steps[0], Step { name: "dock.size".into(), was: json!(72), became: json!(48) });
        assert_eq!(journal.steps[1], Step { name: "bar.clock24h".into(), was: json!(true), became: Value::Null });
    }

    #[test]
    fn a_reset_that_refuses_changes_nothing_and_leaves_what_could_be_taken_back() {
        let mut s = Settings::default();
        s.dock.size = 72;
        reset(&mut s, &names(&["dock.size"])).unwrap();
        s.bar.height = 30;
        let before = s.clone();
        for refused in [
            names(&["bar.height", "dock.pins"]),
            names(&["bar.height", "general.startAtLogin"]),
            names(&["bar.height", "general.hideTaskbar"]),
            names(&["bar.height", "general.inPlace"]),
            names(&["bar.height", "dock.nothing"]),
            names(&["bar.height", "dock"]),
            names(&["bar.height", "dock.pins.0"]),
            names(&[]),
        ] {
            assert!(reset(&mut s, &refused).is_err(), "{refused:?}");
            assert_eq!(s, before, "{refused:?}");
        }
        // The limit is written out, as the contract and the stand-in have it: a limit that moves here alone is a fault.
        assert_eq!(MOST_RESETS, 256);
        let names_of = |count: usize| -> Vec<String> { (0..count).map(|_| "bar.height".to_owned()).collect() };
        assert!(reset(&mut s, &names_of(257)).is_err());
        assert_eq!(reset(&mut s, &names_of(257)).unwrap_err(), "a reset names 1 to 256 settings, not 257");
        assert_eq!(s, before);
        assert!(reset(&mut s, &names_of(256)).is_ok(), "256 are still allowed");
    }

    #[test]
    fn a_reset_that_changes_nothing_leaves_the_journal_of_the_one_before_alone() {
        let mut s = Settings::default();
        s.dock.size = 72;
        reset(&mut s, &names(&["dock.size"])).unwrap();
        let held = s.undo.clone();
        assert!(held.is_some());
        // Pressed again: the values are the usual ones already, and the earlier reset can still be taken back.
        reset(&mut s, &names(&["dock.size", "dock.size", "bar.height"])).unwrap();
        assert_eq!(s.undo, held);
        undo(&mut s);
        assert_eq!(s.dock.size, 72);
        assert_eq!(s.undo, None);
    }

    #[test]
    fn a_second_reset_that_changes_something_takes_the_place_of_the_first() {
        let mut s = Settings::default();
        s.dock.size = 72;
        reset(&mut s, &names(&["dock.size"])).unwrap();
        s.bar.height = 30;
        reset(&mut s, &names(&["bar.height"])).unwrap();
        assert_eq!(s.undo.as_ref().unwrap().names(), ["bar.height"]);
        undo(&mut s);
        assert_eq!((s.bar.height, s.dock.size), (30, 48), "only the last reset is taken back");
    }

    #[test]
    fn taking_it_back_puts_back_what_still_has_the_value_of_the_reset_and_leaves_later_changes() {
        let mut s = Settings::default();
        s.dock.size = 72;
        s.bar.height = 30;
        s.dock.auto_hide = crate::model::DockAutoHide::Always;
        reset(&mut s, &names(&["dock.size", "bar.height", "dock.autoHide"])).unwrap();
        // The person changes one of the three by hand afterwards.
        settings::apply(&mut s, "bar.height", json!(36)).unwrap();
        undo(&mut s);
        assert_eq!(s.dock.size, 72);
        assert_eq!(s.bar.height, 36, "a change made since is not undone");
        assert_eq!(s.dock.auto_hide, crate::model::DockAutoHide::Always);
        assert_eq!(s.undo, None, "and there is nothing more to take back");
    }

    #[test]
    fn taking_back_with_nothing_to_take_back_is_no_error_and_no_change() {
        let mut s = Settings::default();
        s.dock.size = 72;
        let before = s.clone();
        undo(&mut s);
        assert_eq!(s, before);
    }

    #[test]
    fn it_does_not_touch_the_grid_the_folders_or_the_pins() {
        use crate::model::{GridItem, KeptFolder};
        let mut s = Settings::default();
        s.dock.pins = vec!["a".into(), "b".into()];
        s.grid = vec![GridItem::App("x".into())];
        s.folders = vec![KeptFolder { path: r"D:\Work".into(), name: "Work".into() }];
        s.dock.size = 72;
        reset(&mut s, &names(&["dock.size"])).unwrap();
        undo(&mut s);
        assert_eq!((s.dock.pins.len(), s.grid.len(), s.folders.len(), s.dock.size), (2, 1, 1, 72));
    }

    #[test]
    fn a_journal_that_was_written_by_hand_cannot_reach_what_a_reset_never_touches() {
        let mut s = Settings::default();
        s.dock.pins = vec!["a".into()];
        s.general.start_at_login = true;
        s.dock.size = 48;
        let mut journal = Some(Journal {
            what: What::Reset,
            steps: vec![
                Step { name: "dock.pins".into(), was: json!([]), became: json!(["a"]) },
                Step { name: "general.startAtLogin".into(), was: json!(false), became: json!(true) },
                Step { name: "dock".into(), was: json!({}), became: json!({}) },
                Step { name: "nothing.at.all".into(), was: json!(1), became: json!(1) },
                Step { name: "dock.size".into(), was: json!(60), became: json!(48) },
                Step { name: "dock.size".into(), was: json!(30), became: json!(48) },
            ],
        });
        tidy(&mut journal);
        assert_eq!(journal.as_ref().unwrap().steps, [Step { name: "dock.size".into(), was: json!(60), became: json!(48) }]);
        s.undo = journal;
        undo(&mut s);
        assert_eq!((s.dock.size, s.dock.pins.len(), s.general.start_at_login), (60, 1, true));

        let mut nothing_left = Some(Journal { what: What::Reset, steps: vec![Step { name: "dock.pins".into(), was: json!([]), became: json!([]) }] });
        tidy(&mut nothing_left);
        assert_eq!(nothing_left, None);
    }

    #[test]
    fn a_value_that_is_refused_now_does_not_stop_the_rest_from_going_back() {
        let mut s = Settings::default();
        s.dock.size = 48;
        s.bar.height = 28;
        s.undo = Some(Journal {
            what: What::Reset,
            steps: vec![
                Step { name: "dock.position".into(), was: json!("nowhere"), became: json!("bottom") },
                Step { name: "dock.size".into(), was: json!("big"), became: json!(48) },
                Step { name: "bar.height".into(), was: json!(30), became: json!(28) },
            ],
        });
        undo(&mut s);
        assert_eq!((s.bar.height, s.dock.size), (30, 48));
        assert_eq!(s.undo, None);
    }

    #[test]
    fn a_journal_is_read_entry_by_entry_and_has_the_shape_the_file_promises() {
        let journal = Journal { what: What::Reset, steps: vec![Step { name: "dock.size".into(), was: json!(72), became: json!(48) }] };
        let written = serde_json::to_value(&journal).unwrap();
        assert_eq!(written, json!({ "what": "reset", "steps": [{ "name": "dock.size", "was": 72, "became": 48 }] }));
        assert_eq!(read(&written), Some(journal));

        let torn = json!({ "what": "reset", "steps": [
            { "name": "dock.size", "was": 72, "became": 48 },
            { "name": 5, "was": 1, "became": 2 },
            { "name": "bar.height", "became": 28 },
            "nonsense",
            { "name": "bar.clock24h", "was": null, "became": true }
        ] });
        let read = read(&torn).unwrap();
        assert_eq!(read.names(), ["dock.size", "bar.clock24h"]);
        assert_eq!(read.steps[1].was, Value::Null);
        for bad in [json!(5), json!({ "what": "later", "steps": [] }), json!({ "what": "reset" }), json!({ "what": "reset", "steps": 3 }), json!({})] {
            assert_eq!(super::read(&bad), None, "{bad}");
        }
    }

    /// A copy of `settings` with `changes` applied, as a command that records them would make it.
    fn made(settings: &Settings, what: What, changes: &[(&str, Value)]) -> Settings {
        let mut after = settings.clone();
        for (name, value) in changes {
            settings::apply(&mut after, name, value.clone()).unwrap();
        }
        let names: Vec<String> = changes.iter().map(|(name, _)| (*name).to_owned()).collect();
        record(settings, &mut after, what, &names);
        after
    }

    #[test]
    fn a_style_is_kept_and_taking_it_back_puts_back_what_there_was() {
        let mut s = Settings::default();
        s.dock.size = 60;
        let styled = made(&s, What::Style, &[("dock.size", json!(80)), ("dock.shelf", json!("edge")), ("bar.look", json!("rounded"))]);
        let journal = styled.undo.clone().unwrap();
        assert_eq!(journal.what, What::Style);
        assert_eq!(journal.names(), ["dock.size", "dock.shelf", "bar.look"]);
        assert_eq!(journal.steps[0], Step { name: "dock.size".into(), was: json!(60), became: json!(80) });
        assert_eq!(serde_json::to_value(&journal).unwrap()["what"], "style");
        let mut back = styled;
        undo(&mut back);
        assert_eq!(back, s, "everything is as it was, and no journal is left");
    }

    #[test]
    fn styles_tried_in_a_row_keep_the_first_earlier_value_and_taking_them_back_goes_to_before_the_first() {
        let mut s = Settings::default();
        s.dock.size = 60;
        let first = made(&s, What::Style, &[("dock.size", json!(80)), ("dock.shelf", json!("edge"))]);
        // The second sets one name of the first again and one that the first did not set.
        let second = made(&first, What::Style, &[("dock.size", json!(30)), ("bar.look", json!("rounded"))]);
        let journal = second.undo.clone().unwrap();
        assert_eq!(journal.names(), ["dock.size", "dock.shelf", "bar.look"]);
        assert_eq!(journal.steps[0], Step { name: "dock.size".into(), was: json!(60), became: json!(30) }, "the first earlier value");
        let mut back = second.clone();
        undo(&mut back);
        assert_eq!(back, s);
        // A third that puts a setting back where it was before the first leaves nothing to take back for it.
        let third = made(&second, What::Style, &[("dock.size", json!(60))]);
        assert_eq!(third.undo.as_ref().unwrap().names(), ["dock.shelf", "bar.look"]);
        let all_back = made(&third, What::Style, &[("dock.shelf", json!("free")), ("bar.look", json!("full"))]);
        assert_eq!(all_back.undo, None, "nothing left to take back is no journal");
        assert_eq!(all_back, s);
    }

    #[test]
    fn only_styles_in_a_row_are_joined_a_reset_or_a_file_takes_the_place_of_what_there_was() {
        let mut s = Settings::default();
        s.bar.height = 30;
        let styled = made(&s, What::Style, &[("dock.size", json!(80))]);
        // A reset after a style replaces it, and a style after a reset is a journal of its own.
        let reset_after = {
            let mut after = styled.clone();
            reset(&mut after, &names(&["bar.height"])).unwrap();
            after
        };
        assert_eq!((reset_after.undo.as_ref().unwrap().what, reset_after.undo.unwrap().names()), (What::Reset, vec!["bar.height".to_owned()]));
        let mut reset_first = styled.clone();
        reset(&mut reset_first, &names(&["bar.height"])).unwrap();
        let style_after = made(&reset_first, What::Style, &[("dock.shelf", json!("edge"))]);
        assert_eq!((style_after.undo.as_ref().unwrap().what, style_after.undo.unwrap().names()), (What::Style, vec!["dock.shelf".to_owned()]));
        let file_after = made(&styled, What::File, &[("dock.shelf", json!("edge")), ("dock.size", json!(90))]);
        let journal = file_after.undo.unwrap();
        assert_eq!((journal.what, journal.names()), (What::File, vec!["dock.shelf".to_owned(), "dock.size".to_owned()]));
        assert_eq!(journal.steps[1].was, json!(80), "what the file found, not what there was before the style");
    }

    #[test]
    fn a_change_that_makes_nothing_different_or_reaches_what_a_reset_leaves_alone_is_not_kept() {
        let mut s = Settings::default();
        s.dock.size = 60;
        let styled = made(&s, What::Style, &[("dock.size", json!(80))]);
        // The same style again: nothing is different, and the journal is as it was.
        let again = made(&styled, What::Style, &[("dock.size", json!(80))]);
        assert_eq!(again.undo, styled.undo);
        let other_kind = made(&styled, What::File, &[("dock.size", json!(80))]);
        assert_eq!(other_kind.undo, styled.undo);
        // Names that no journal may hold are left out of it, whoever asks.
        let mut after = Settings::default();
        after.dock.pins = vec!["a".into()];
        after.general.start_at_login = true;
        after.search.learn = true;
        after.bar.height = 30;
        record(&Settings::default(), &mut after, What::File, &names(&["dock.pins", "general.startAtLogin", "search.learn", "bar.height", "no.such"]));
        assert_eq!(after.undo.as_ref().unwrap().names(), ["bar.height"]);
        let mut left = Settings::default();
        left.dock.pins = vec!["a".into()];
        let before = left.clone();
        record(&Settings::default(), &mut left, What::File, &names(&["dock.pins"]));
        assert_eq!(left, before, "nothing that can be put back: no journal");
    }

    #[test]
    fn names_with_two_dots_are_reset_and_taken_back_like_any_other() {
        use crate::model::ItemPlace;
        let mut s = Settings::default();
        s.dock.items.today = ItemPlace::Start;
        s.dock.items.bin = ItemPlace::Off;
        reset(&mut s, &names(&["dock.items.today", "dock.items.bin", "dock.items.files"])).unwrap();
        assert_eq!((s.dock.items.today, s.dock.items.bin), (ItemPlace::Off, ItemPlace::End));
        assert_eq!(s.undo.as_ref().unwrap().names(), ["dock.items.today", "dock.items.bin"], "files was the usual value already");
        undo(&mut s);
        assert_eq!((s.dock.items.today, s.dock.items.bin), (ItemPlace::Start, ItemPlace::Off));
        // The group is no setting, so it cannot be named; and a journal written by hand that names one is tidied.
        assert!(reset(&mut s, &names(&["dock.items"])).is_err());
        let mut journal = Some(Journal {
            what: What::Style,
            steps: vec![
                Step { name: "dock.items".into(), was: json!({}), became: json!({}) },
                Step { name: "dock.items.today".into(), was: json!("off"), became: json!("start") },
            ],
        });
        tidy(&mut journal);
        assert_eq!(journal.unwrap().names(), ["dock.items.today"]);
        // And the three words are what a file says.
        for (what, word) in [(What::Reset, "reset"), (What::Style, "style"), (What::File, "file")] {
            assert_eq!(serde_json::to_value(what).unwrap(), word);
            assert_eq!(read(&json!({ "what": word, "steps": [] })).map(|journal| journal.what), Some(what));
        }
        assert_eq!((What::of_word("style"), What::of_word("reset"), What::of_word("file"), What::of_word("")), (Some(What::Style), None, None, None));
    }
}
