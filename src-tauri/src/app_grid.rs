//! What the App Grid and Settings ask of the list of apps: the apps that are installed, how the person has arranged them, which of them
//! are hidden from the grid, and which one was in view when the grid was last put away.
//!
//! The arrangement and the hidden apps are kept with the settings (`Settings::grid`, `Settings::grid_hidden`). The one in view is kept in
//! memory only, for as long as the program runs: it is where the grid opens again, and it is nothing to write down.

use std::sync::Arc;

use wowos_shell::catalog;
use wowos_shell::model::GridItem;
use wowos_shell::settings::{MAX_GRID_APPS, MAX_PIN_LEN};
use serde::Serialize;
use tauri::{Emitter, State, WebviewWindow};

use crate::store::{Shared, lock};
use crate::wallpapers;

type Core<'a> = State<'a, Arc<Shared>>;

/// The App Grid's own window.
const GRID: &str = "grid";

/// One installed app, for Search and the App Grid. Its icon is asked for by id.
#[derive(Serialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    /// One of Windows' administrative tools: found by Search, left out of the App Grid.
    pub tool: bool,
    /// The file manager. It has a place of its own in the dock and is not one of the apps that are kept there or not.
    pub fixed: bool,
    /// The person has hidden it from the App Grid. Only the App Grid's own list says so, and only of an app that is hidden.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl From<&catalog::Entry> for AppEntry {
    fn from(entry: &catalog::Entry) -> AppEntry {
        AppEntry { id: entry.id.clone(), name: entry.name.clone(), tool: entry.tool, fixed: catalog::is_file_manager(&entry.id), hidden: false }
    }
}

/// What the App Grid shows: the installed apps, by name, with those that are hidden marked, and how the person has arranged them.
#[derive(Serialize)]
pub struct AppGrid {
    pub apps: Vec<AppEntry>,
    pub items: Vec<GridItem>,
}

/// The apps of the grid: the tools of Windows are left out, and an app that is in `hidden` is marked as hidden.
fn grid_apps(list: &[catalog::Entry], hidden: &[String]) -> Vec<AppEntry> {
    list.iter()
        .filter(|entry| !entry.tool)
        .map(|entry| AppEntry { hidden: hidden.contains(&entry.id), ..AppEntry::from(entry) })
        .collect()
}

#[tauri::command]
pub fn app_grid(shared: Core) -> AppGrid {
    AppGrid { apps: grid_apps(&shared.apps(), &shared.grid_hidden()), items: shared.grid() }
}

/// The person has arranged the App Grid. `items` is all of it, in its order; it is tidied and kept with the settings.
#[tauri::command]
pub fn arrange_apps(window: WebviewWindow, shared: Core, items: Vec<GridItem>) -> Result<(), &'static str> {
    if window.label() != GRID {
        return Err("only for the App Grid");
    }
    shared.change_settings(|settings| settings.grid = items);
    Ok(())
}

/// Whether this window may hide apps from the grid and bring them back: the grid itself, with its menu, and Settings, whose page lists them.
fn may_hide(label: &str) -> bool {
    label == GRID || label == wallpapers::WINDOW
}

/// The hidden apps after `id` is hidden or brought back: the new list, `None` where nothing changes, or why it is refused. Only an app that
/// is installed can be hidden, but one that is hidden can always be brought back, also when it has been uninstalled since.
fn hidden_after(hidden: &[String], id: &str, hide: bool, listed: bool) -> Result<Option<Vec<String>>, &'static str> {
    if id.is_empty() || id.len() > MAX_PIN_LEN {
        return Err("not an app");
    }
    let there = hidden.iter().any(|one| one == id);
    match (hide, there) {
        (true, true) | (false, false) => Ok(None),
        (true, false) if !listed => Err("not an app"),
        (true, false) if hidden.len() >= MAX_GRID_APPS => Err("too many"),
        (true, false) => Ok(Some(hidden.iter().cloned().chain([id.to_owned()]).collect())),
        (false, true) => Ok(Some(hidden.iter().filter(|one| *one != id).cloned().collect())),
    }
}

/// Hides an app from the App Grid, or brings it back. Only the App Grid and Settings may. The pages are told with `apps://changed`.
#[tauri::command]
pub fn grid_hide(window: WebviewWindow, shared: Core, id: String, hidden: bool) -> Result<(), &'static str> {
    if !may_hide(window.label()) {
        return Err("only for the App Grid and Settings");
    }
    let after = hidden_after(&shared.grid_hidden(), &id, hidden, shared.is_listed(&id))?;
    if let Some(after) = after {
        shared.change_settings(|settings| settings.grid_hidden = after);
        let _ = shared.app.emit("apps://changed", ());
    }
    Ok(())
}

/// The id that is kept as the first app in view: nothing, or an id that is no longer than an app's.
fn at_of(id: Option<String>) -> Result<Option<String>, &'static str> {
    match id {
        Some(id) if id.is_empty() || id.len() > MAX_PIN_LEN || id.chars().any(char::is_control) => Err("not an app"),
        other => Ok(other),
    }
}

/// The App Grid says which app is first in view as it is put away, so that it opens at the same place again. Kept in memory only.
#[tauri::command]
pub fn grid_at(window: WebviewWindow, shared: Core, id: Option<String>) -> Result<(), &'static str> {
    if window.label() != GRID {
        return Err("only for the App Grid");
    }
    *lock(&shared.grid_at) = at_of(id)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, tool: bool) -> catalog::Entry {
        catalog::Entry { id: id.into(), name: id.to_uppercase(), launch: String::new(), target: None, program: None, tool }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn the_grid_marks_the_apps_that_are_hidden_and_leaves_out_the_tools() {
        let list = [entry("a", false), entry("b", false), entry("tool", true)];
        let apps = grid_apps(&list, &ids(&["b", "gone"]));
        assert_eq!(apps.iter().map(|app| (app.id.as_str(), app.hidden)).collect::<Vec<_>>(), [("a", false), ("b", true)]);
        let said = serde_json::to_value(&apps).unwrap();
        assert!(said[0].get("hidden").is_none(), "only an app that is hidden says so");
        assert_eq!(said[1]["hidden"], true);
        // Search's list never says it: an app that is hidden from the grid is still found there.
        assert!(serde_json::to_value(AppEntry::from(&list[1])).unwrap().get("hidden").is_none());
    }

    #[test]
    fn hiding_adds_once_and_bringing_back_removes_and_what_is_not_an_app_is_refused() {
        let none: Vec<String> = Vec::new();
        assert_eq!(hidden_after(&none, "a", true, true), Ok(Some(ids(&["a"]))));
        assert_eq!(hidden_after(&ids(&["a"]), "a", true, true), Ok(None), "already hidden");
        assert_eq!(hidden_after(&ids(&["a", "b"]), "a", false, true), Ok(Some(ids(&["b"]))));
        assert_eq!(hidden_after(&ids(&["a"]), "b", false, true), Ok(None), "not hidden");
        assert_eq!(hidden_after(&none, "x", true, false), Err("not an app"), "not installed");
        assert_eq!(hidden_after(&ids(&["x"]), "x", false, false), Ok(Some(none.clone())), "gone since, and still brought back");
        assert_eq!(hidden_after(&none, "", true, true), Err("not an app"));
        assert_eq!(hidden_after(&none, &"x".repeat(MAX_PIN_LEN + 1), true, true), Err("not an app"));
        let full: Vec<String> = (0..MAX_GRID_APPS).map(|n| n.to_string()).collect();
        assert_eq!(hidden_after(&full, "new", true, true), Err("too many"));
        assert!(hidden_after(&full, "5", false, true).unwrap().is_some(), "one can always be brought back");
    }

    #[test]
    fn only_the_grid_and_settings_may_hide() {
        assert!(may_hide("grid") && may_hide("settings"));
        for label in ["search", "dock", "bar", "quick", "overview", ""] {
            assert!(!may_hide(label), "{label}");
        }
    }

    #[test]
    fn the_app_in_view_is_nothing_or_an_id_and_never_a_long_or_odd_one() {
        assert_eq!(at_of(None), Ok(None));
        assert_eq!(at_of(Some("Contoso.Notes".into())), Ok(Some("Contoso.Notes".into())));
        assert_eq!(at_of(Some(String::new())), Err("not an app"));
        assert_eq!(at_of(Some("a\nb".into())), Err("not an app"));
        assert_eq!(at_of(Some("x".repeat(MAX_PIN_LEN + 1))), Err("not an app"));
    }
}
