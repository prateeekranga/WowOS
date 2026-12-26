//! Turns what the tracker sees, plus the person's pinned apps, into the dock's contents and the
//! description of the app in front.

use crate::catalog::is_file_manager;
use crate::folders;
use crate::model::{DockApp, DockItem, DockSpecial, FrontApp, KeptFolder, WindowInfo};
use crate::settings::MAX_PINS;
use crate::tracker::{AppMeta, AppSnapshot, Snapshot};

/// Icon keys of the items that are not apps. The colon keeps them apart from app ids.
pub const ICON_FILES: &str = ":files";
pub const ICON_GRID: &str = ":grid";
pub const ICON_DOWNLOADS: &str = ":downloads";
pub const ICON_BIN: &str = ":bin";
pub const ICON_BIN_FULL: &str = ":bin-full";

/// Ids of the items that are not apps. An app's id is its Windows identifier or the path of its
/// program, which is never one of these in practice but could be: an app chooses its own
/// identifier. The page keys its list on the id, so an app that took one would show up as a second
/// item with the same key. Pins that carry one are dropped when settings are read or changed, and
/// `dock` itself leaves out an app, pinned or running, whose id is one of these.
pub const ID_FILES: &str = "files";
pub const ID_GRID: &str = "grid";
pub const ID_DOWNLOADS: &str = "downloads";
pub const ID_BIN: &str = "bin";
pub const ID_SEPARATOR: &str = "sep-1";

/// Whether `id` belongs to one of the dock's own items or to a folder that is kept there. Such an id is never an app, so it can
/// never be pinned, and a pin that carries one is dropped when settings are read or changed.
pub fn is_reserved(id: &str) -> bool {
    [ID_FILES, ID_GRID, ID_DOWNLOADS, ID_BIN, ID_SEPARATOR].contains(&id) || folders::is_id(id)
}

/// Whether an app may be moved or pinned in the dock. The core decides this again for every
/// request, whatever the page checked: `id` must name an app (not empty, not one of the dock's
/// own items, not the file manager, which has a place of its own that nothing can take) and the
/// dock must know it: pinned, running now, or in the list of installed apps. The three flags are
/// what the caller found out about `id`. Unpinning is not checked, so that a bad pin can always
/// be taken away.
pub fn check_movable(id: &str, pinned: bool, running: bool, listed: bool) -> Result<(), String> {
    refuse_unmovable(id)?;
    if pinned || running || listed { Ok(()) } else { Err(format!("{id:?} is not an app the dock knows")) }
}

fn refuse_unmovable(id: &str) -> Result<(), String> {
    // Files has a place of its own that nothing can take or change, so its pin would only be a
    // hidden entry in the list.
    if id.is_empty() || is_reserved(id) || is_file_manager(id) { Err(format!("{id:?} cannot be moved in the dock")) } else { Ok(()) }
}

/// Puts the pinned app `id` just before the pinned app `before`, or last when `before` is `None`
/// or is not pinned. An app that was not pinned is pinned there. A request to go before itself
/// leaves an app where it is (and pins it last if it was not pinned). The interface mirrors this
/// as `movePin` in `ui/src/lib/dock/reorder.ts`; the two are held to one table of cases,
/// `dock_reorder_cases.json`.
fn move_pin(pins: &mut Vec<String>, id: &str, before: Option<&str>) {
    if before == Some(id) {
        if !pins.iter().any(|pin| pin == id) {
            pins.push(id.to_owned());
        }
        return;
    }
    pins.retain(|pin| pin != id);
    match before.and_then(|b| pins.iter().position(|pin| pin == b)) {
        Some(at) => pins.insert(at, id.to_owned()),
        None => pins.push(id.to_owned()),
    }
}

/// What dragging an icon in the dock does to the pins: app `id` goes in front of app `before`, or
/// last when `before` is `None`, and is pinned if it was not.
///
/// Returns the new list, or `None` when the move changes nothing, so nothing needs writing.
/// Refuses an id that is empty, one of the dock's own items or the file manager, and a move that
/// would pin one app more than `settings::MAX_PINS`: reading the settings would drop one pin from
/// the end of the list, which is not the one the person was moving, and say nothing about it.
///
/// Pins the dock does not show (the file manager's) stay in the list at their place relative to
/// their neighbours. So a move that leaves the visible order as it was can still change the list
/// (`[a, H, b]` with `a` before `b` gives `[H, a, b]`); that is harmless and is written.
pub fn reorder(pins: &[String], id: &str, before: Option<&str>) -> Result<Option<Vec<String>>, String> {
    refuse_unmovable(id)?;
    let mut moved = pins.to_vec();
    move_pin(&mut moved, id, before);
    // Only a list that grows is refused: one that is already too long (it cannot be, once read)
    // can still be reordered.
    if moved.len() > pins.len() && moved.len() > MAX_PINS {
        return Err(format!("the dock keeps at most {MAX_PINS} pinned apps"));
    }
    Ok((moved != pins).then_some(moved))
}

/// The names shown for items that are not apps.
#[derive(Clone, Debug)]
pub struct Labels {
    pub files: String,
    pub grid: String,
    pub downloads: String,
    pub bin: String,
    pub desktop: String,
}

impl Default for Labels {
    fn default() -> Self {
        Labels {
            files: "Files".into(),
            grid: "App Grid".into(),
            downloads: "Downloads".into(),
            bin: "Recycle Bin".into(),
            desktop: "Desktop".into(),
        }
    }
}

fn windows_of(app: &AppSnapshot, front: Option<isize>) -> Vec<WindowInfo> {
    app.windows
        .iter()
        .map(|w| WindowInfo { id: w.id as i64, title: w.title.clone(), minimized: w.minimized, focused: front == Some(w.id) })
        .collect()
}

fn running_app(app: &AppSnapshot, pinned: bool, front: Option<isize>) -> DockApp {
    DockApp {
        id: app.meta.id.clone(),
        name: app.meta.name.clone(),
        icon: app.meta.id.clone(),
        pinned,
        running: true,
        attention: app.attention,
        launching: false,
        elevated: app.meta.elevated,
        windows: windows_of(app, front),
    }
}

/// The dock, left to right: the file manager and the app grid, pinned apps in the person's order,
/// other running apps in the order they appeared, then the folders that are kept there, downloads and the recycle bin.
///
/// `describe` supplies the name of a pinned app that is not running.
pub fn dock(
    pins: &[String],
    folders: &[KeptFolder],
    snapshot: &Snapshot,
    launching: &[String],
    bin_full: bool,
    labels: &Labels,
    mut describe: impl FnMut(&str) -> AppMeta,
) -> Vec<DockItem> {
    let front = snapshot.front.window;
    let special = |id: &str, name: &str, icon: &str| DockSpecial { id: id.into(), name: name.into(), icon: icon.into(), full: None };

    let mut items = Vec::with_capacity(pins.len() + snapshot.apps.len() + folders.len() + 5);
    // While the file manager has windows open, its place at the start of the dock shows them.
    let file_manager = snapshot.apps.iter().find(|a| is_file_manager(&a.meta.id));
    match file_manager {
        Some(app) => {
            let mut files = running_app(app, true, front);
            files.name = labels.files.clone();
            files.icon = ICON_FILES.into();
            items.push(DockItem::App(files));
        }
        None => items.push(DockItem::Files(special(ID_FILES, &labels.files, ICON_FILES))),
    }
    items.push(DockItem::Grid(special(ID_GRID, &labels.grid, ICON_GRID)));

    for pin in pins.iter().filter(|pin| !is_file_manager(pin) && !is_reserved(pin)) {
        match snapshot.apps.iter().find(|a| &a.meta.id == pin) {
            Some(app) => items.push(DockItem::App(running_app(app, true, front))),
            None => {
                let meta = describe(pin);
                items.push(DockItem::App(DockApp {
                    id: pin.clone(),
                    name: meta.name,
                    icon: pin.clone(),
                    pinned: true,
                    launching: launching.contains(pin),
                    elevated: false,
                    ..Default::default()
                }));
            }
        }
    }
    for app in &snapshot.apps {
        // An app that chose the id of one of the dock's own items is not shown: it would be a
        // second item with the same key. It is still running and reachable in the usual ways.
        if !pins.contains(&app.meta.id) && !is_file_manager(&app.meta.id) && !is_reserved(&app.meta.id) {
            items.push(DockItem::App(running_app(app, false, front)));
        }
    }

    items.push(DockItem::Separator { id: ID_SEPARATOR.into() });
    items.extend(folders.iter().map(|folder| {
        let id = folders::id_of(&folder.path);
        DockItem::Folder(special(&id, &folder.name, &id))
    }));
    items.push(DockItem::Downloads(special(ID_DOWNLOADS, &labels.downloads, ICON_DOWNLOADS)));
    items.push(DockItem::Bin(DockSpecial {
        id: ID_BIN.into(),
        name: labels.bin.clone(),
        icon: if bin_full { ICON_BIN_FULL } else { ICON_BIN }.into(),
        full: Some(bin_full),
    }));
    items
}

/// The app in front, for the menu bar. With nothing in front it describes the desktop.
pub fn front(snapshot: &Snapshot, labels: &Labels) -> FrontApp {
    let found = snapshot.front.app_id.as_ref().and_then(|id| snapshot.apps.iter().find(|a| &a.meta.id == id));
    match found {
        Some(app) => FrontApp {
            app_id: Some(app.meta.id.clone()),
            name: app.meta.name.clone(),
            icon: Some(app.meta.id.clone()),
            window_id: snapshot.front.window.map(|w| w as i64),
            window_title: snapshot.front.title.clone(),
            maximized: snapshot.front.maximized,
            fullscreen: snapshot.front.fullscreen,
            elevated: app.meta.elevated,
            windows: windows_of(app, snapshot.front.window),
        },
        None => FrontApp { name: labels.desktop.clone(), ..Default::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::{Front, WindowSnapshot};

    fn meta(id: &str) -> AppMeta {
        AppMeta { id: id.into(), name: id.to_uppercase(), aumid: None, exe: None, elevated: false }
    }

    fn app(id: &str, windows: &[isize]) -> AppSnapshot {
        AppSnapshot {
            meta: meta(id),
            attention: false,
            windows: windows.iter().map(|w| WindowSnapshot { id: *w, title: format!("w{w}"), minimized: false }).collect(),
        }
    }

    fn ids(items: &[DockItem]) -> Vec<String> {
        items.iter().map(|item| item.id().to_owned()).collect()
    }

    #[test]
    fn pins_come_first_in_their_order_then_other_running_apps() {
        let snapshot = Snapshot { apps: vec![app("z", &[1]), app("b", &[2]), app("y", &[3])], ..Snapshot::default() };
        let pins = ["a".to_string(), "b".to_string()];
        let items = dock(&pins, &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        assert_eq!(ids(&items), ["files", "grid", "a", "b", "z", "y", "sep-1", "downloads", "bin"]);
        let DockItem::App(a) = &items[2] else { panic!() };
        assert!(a.pinned && !a.running && a.windows.is_empty());
        let DockItem::App(b) = &items[3] else { panic!() };
        assert!(b.pinned && b.running);
        let DockItem::App(z) = &items[4] else { panic!() };
        assert!(!z.pinned && z.running);
    }

    #[test]
    fn kept_folders_stand_between_the_line_and_downloads_in_their_order() {
        let folder = |path: &str, name: &str| KeptFolder { path: path.into(), name: name.into() };
        let kept = [folder(r"D:\Work", "Work"), folder(r"C:\Users\ann\Pictures", "Pictures")];
        let items = dock(&[], &kept, &Snapshot::default(), &[], false, &Labels::default(), |id| meta(id));
        let (work, pictures) = (folders::id_of(r"D:\Work"), folders::id_of(r"C:\Users\ann\Pictures"));
        assert_eq!(ids(&items), ["files", "grid", "sep-1", work.as_str(), pictures.as_str(), "downloads", "bin"]);
        let DockItem::Folder(first) = &items[3] else { panic!() };
        assert_eq!((first.name.as_str(), first.icon == work, first.full), ("Work", true, None));
        assert!(!serde_json::to_string(&items).unwrap().contains("ann"), "no page is told where one is");
        // Neither the folder nor an app that calls itself like one can be pinned among the apps.
        assert!(is_reserved(&work) && check_movable(&work, true, true, true).is_err());
        assert!(reorder(&["a".to_string()], &work, None).is_err());
    }

    #[test]
    fn a_hidden_file_manager_pin_does_not_show_and_does_not_move_the_others() {
        let pins = ["a".to_string(), "Microsoft.Windows.Explorer".to_string(), "b".to_string()];
        // Not running: the dock's own Files item, then the pins without the hidden one.
        let items = dock(&pins, &[], &Snapshot::default(), &[], false, &Labels::default(), |id| meta(id));
        assert_eq!(ids(&items), ["files", "grid", "a", "b", "sep-1", "downloads", "bin"]);
        // Running: the file manager appears once, in the first slot, and not again among the pins.
        let snapshot = Snapshot { apps: vec![app("Microsoft.Windows.Explorer", &[7]), app("b", &[8])], ..Snapshot::default() };
        let items = dock(&pins, &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        assert_eq!(ids(&items), ["Microsoft.Windows.Explorer", "grid", "a", "b", "sep-1", "downloads", "bin"]);
        // A pin spelled as the program's path is the same item.
        let pins = ["a".to_string(), r"C:\Windows\explorer.exe".to_string(), "b".to_string()];
        let items = dock(&pins, &[], &Snapshot::default(), &[], false, &Labels::default(), |id| meta(id));
        assert_eq!(ids(&items), ["files", "grid", "a", "b", "sep-1", "downloads", "bin"]);
    }

    #[test]
    fn the_docks_own_items_are_the_reserved_ids() {
        let snapshot = Snapshot { apps: vec![app("a", &[1])], ..Snapshot::default() };
        let items = dock(&[], &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        for item in &items {
            match item {
                DockItem::App(a) => assert!(!is_reserved(&a.id), "{}", a.id),
                DockItem::Files(s) | DockItem::Grid(s) | DockItem::Folder(s) | DockItem::Downloads(s) | DockItem::Bin(s) => assert!(is_reserved(&s.id), "{}", s.id),
                DockItem::Separator { id } => assert!(is_reserved(id), "{id}"),
            }
        }
        // All five, and nothing else that could be an app's id.
        for id in ["files", "grid", "downloads", "bin", "sep-1"] {
            assert!(is_reserved(id), "{id}");
        }
        for id in ["", "Files", "bin ", "Microsoft.Windows.Explorer", r"C:\Apps\bin.exe", "a"] {
            assert!(!is_reserved(id), "{id:?}");
        }
    }

    #[test]
    fn an_app_that_took_the_id_of_a_dock_item_does_not_make_a_second_item_with_that_key() {
        // Running apps whose own identifiers are the dock's words, and pins that were not cleaned.
        let snapshot = Snapshot {
            apps: vec![app("bin", &[1]), app("a", &[2]), app("grid", &[3]), app("sep-1", &[4])],
            ..Snapshot::default()
        };
        let pins = ["files".to_string(), "a".to_string(), "downloads".to_string()];
        let items = dock(&pins, &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        let all = ids(&items);
        assert_eq!(all, ["files", "grid", "a", "sep-1", "downloads", "bin"]);
        let mut sorted = all.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "no key twice: {all:?}");
        // The items that are there are the dock's own, not those apps.
        assert!(items.iter().all(|item| !matches!(item, DockItem::App(a) if is_reserved(&a.id))));
    }

    #[test]
    fn what_may_be_moved_is_an_app_the_dock_knows() {
        // Known in any one of three ways.
        assert!(check_movable("a", true, false, false).is_ok());
        assert!(check_movable("a", false, true, false).is_ok());
        assert!(check_movable("a", false, false, true).is_ok());
        // Not known at all.
        assert!(check_movable("a", false, false, false).is_err());
        // Never, however well known.
        for id in ["", "files", "grid", "downloads", "bin", "sep-1", "Microsoft.Windows.Explorer", r"C:\Windows\EXPLORER.EXE"] {
            assert!(check_movable(id, true, true, true).is_err(), "{id:?}");
        }
        // The message says what was refused.
        assert!(check_movable("bin", true, true, true).unwrap_err().contains("bin"));
    }

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        pins: Vec<String>,
        id: String,
        before: Option<String>,
        expect: Option<Vec<String>>,
        error: bool,
    }

    /// The table the page's `movePin` test reads too (`ui/src/lib/dock/reorder.test.ts`).
    fn cases() -> Vec<Case> {
        serde_json::from_str(include_str!("dock_reorder_cases.json")).expect("dock_reorder_cases.json is a list of cases")
    }

    #[test]
    fn the_table_of_cases_is_consistent() {
        let cases = cases();
        assert!(cases.len() >= 30);
        let mut names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), cases.len(), "every case has a name of its own");
        for case in &cases {
            let what = &case.name;
            if case.error {
                assert!(case.expect.is_none(), "{what}: a refused move has no result");
            }
            if let Some(expect) = &case.expect {
                assert_ne!(expect, &case.pins, "{what}: null, not the same list, says nothing changes");
                // No app twice, and exactly one more entry only for an app that was not pinned.
                let mut sorted = expect.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(sorted.len(), expect.len(), "{what}: pinned twice");
                let grows = usize::from(!case.pins.contains(&case.id));
                assert_eq!(expect.len(), case.pins.len() + grows, "{what}");
            }
        }
        assert!(cases.iter().any(|c| c.pins.iter().any(|p| p == "H") && !c.error), "hidden-pin cases are there");
    }

    #[test]
    fn reorder_agrees_with_the_table_of_cases() {
        // `H` stands for the file manager's own pin, which the dock does not show; it has two spellings.
        for file_manager in ["Microsoft.Windows.Explorer", r"C:\Windows\explorer.exe"] {
            let real = |id: &str| if id == "H" { file_manager.to_owned() } else { id.to_owned() };
            for case in cases() {
                let pins: Vec<String> = case.pins.iter().map(|p| real(p)).collect();
                let before = case.before.as_deref().map(real);
                let got = reorder(&pins, &real(&case.id), before.as_deref());
                let what = format!("{} ({file_manager})", case.name);
                if case.error {
                    assert!(got.is_err(), "{what}: {got:?}");
                    continue;
                }
                let expect = case.expect.as_ref().map(|list| list.iter().map(|p| real(p)).collect::<Vec<_>>());
                assert_eq!(got, Ok(expect), "{what}");
            }
        }
    }

    #[test]
    fn reorder_refuses_the_docks_own_ids_and_leaves_the_list_alone() {
        let pins = vec!["a".to_string(), "b".to_string()];
        for id in ["files", "grid", "downloads", "bin", "sep-1", ""] {
            assert!(reorder(&pins, id, None).is_err(), "{id:?}");
            assert!(reorder(&pins, id, Some("a")).is_err(), "{id:?}");
        }
        assert_eq!(pins, ["a", "b"]);
    }

    fn pinned(count: usize) -> Vec<String> {
        (0..count).map(|n| format!("app{n}")).collect()
    }

    #[test]
    fn a_move_never_makes_the_list_longer_than_the_settings_keep() {
        // One short of the limit: a new app is pinned, and the list is exactly full.
        let pins = pinned(MAX_PINS - 1);
        let got = reorder(&pins, "new", Some("app5")).unwrap().unwrap();
        assert_eq!(got.len(), MAX_PINS);
        assert_eq!(got[5], "new");
        // At the limit: a new app would push one out, at the end or in front of another. Refused, and said so.
        let full = pinned(MAX_PINS);
        for before in [None, Some("app5"), Some("app0")] {
            let refused = reorder(&full, "new", before).unwrap_err();
            assert!(refused.contains(&MAX_PINS.to_string()), "{refused}");
        }
        // Moving a pin that is already there is no growth: allowed at the limit, and `None` when nothing changes.
        let moved = reorder(&full, "app0", Some("app5")).unwrap().unwrap();
        assert_eq!(moved.len(), MAX_PINS);
        assert_eq!(moved[4], "app0");
        assert_eq!(reorder(&full, "app199", None).unwrap(), None);
        // The settings would not have kept 201: no pin that was already there is lost by a move that was allowed.
        let mut s = crate::model::Settings::default();
        s.dock.pins = moved.clone();
        crate::settings::sanitize(&mut s);
        assert_eq!(s.dock.pins, moved);
    }

    #[test]
    fn nobody_ends_up_pinned_twice() {
        let pins: Vec<String> = ["a", "b", "c"].iter().map(|p| p.to_string()).collect();
        for id in ["a", "b", "c", "z"] {
            for before in [None, Some("a"), Some("b"), Some("c"), Some("z"), Some("nope")] {
                let result = reorder(&pins, id, before).unwrap().unwrap_or_else(|| pins.clone());
                assert_eq!(result.iter().filter(|pin| *pin == id).count(), 1, "{id} before {before:?}");
                assert_eq!(result.len(), if id == "z" { 4 } else { 3 }, "{id} before {before:?}");
            }
        }
    }

    #[test]
    fn the_file_manager_shows_its_windows_in_the_files_slot() {
        let snapshot = Snapshot { apps: vec![app("z", &[1]), app("Microsoft.Windows.Explorer", &[2, 3])], ..Snapshot::default() };
        let items = dock(&[], &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        assert_eq!(ids(&items), ["Microsoft.Windows.Explorer", "grid", "z", "sep-1", "downloads", "bin"]);
        let DockItem::App(files) = &items[0] else { panic!() };
        assert_eq!((files.name.as_str(), files.icon.as_str(), files.windows.len(), files.running), ("Files", ICON_FILES, 2, true));
    }

    #[test]
    fn a_pin_bounces_only_until_its_window_appears() {
        let pins = ["a".to_string()];
        let waiting = dock(&pins, &[], &Snapshot::default(), &["a".to_string()], false, &Labels::default(), |id| meta(id));
        let DockItem::App(a) = &waiting[2] else { panic!() };
        assert!(a.launching);
        let started = Snapshot { apps: vec![app("a", &[1])], ..Snapshot::default() };
        let running = dock(&pins, &[], &started, &["a".to_string()], false, &Labels::default(), |id| meta(id));
        let DockItem::App(a) = &running[2] else { panic!() };
        assert!(!a.launching && a.running);
    }

    #[test]
    fn the_bin_shows_whether_it_holds_anything() {
        let full = dock(&[], &[], &Snapshot::default(), &[], true, &Labels::default(), |id| meta(id));
        let Some(DockItem::Bin(bin)) = full.last() else { panic!() };
        assert_eq!((bin.full, bin.icon.as_str()), (Some(true), ICON_BIN_FULL));
    }

    #[test]
    fn front_names_the_app_and_marks_its_focused_window() {
        let snapshot = Snapshot {
            apps: vec![app("a", &[1, 2])],
            front: Front { window: Some(2), app_id: Some("a".into()), title: "w2".into(), maximized: true, fullscreen: false },
            ..Snapshot::default()
        };
        let f = front(&snapshot, &Labels::default());
        assert_eq!((f.app_id.as_deref(), f.name.as_str(), f.window_id, f.maximized), (Some("a"), "A", Some(2), true));
        assert_eq!(f.windows.iter().map(|w| w.focused).collect::<Vec<_>>(), [false, true]);
        let items = dock(&[], &[], &snapshot, &[], false, &Labels::default(), |id| meta(id));
        let DockItem::App(a) = &items[2] else { panic!() };
        assert!(a.windows[1].focused);
    }

    #[test]
    fn nothing_in_front_is_the_desktop() {
        let f = front(&Snapshot::default(), &Labels::default());
        assert_eq!((f.app_id, f.name.as_str(), f.window_id), (None, "Desktop", None));
    }
}
