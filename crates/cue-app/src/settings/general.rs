//! File: crates/cue-app/src/settings/general.rs
//! Purpose: What the Settings window shows, assembled from `cue_ui::settings` on the view's state: the sidebar with its search results, and the General page as Tauri's `pages/General.tsx` lays it out (Launch at Login and Open Settings on Launch; Appearance: Color Mode and Theme; Performance: Unload Models When Idle), with the mockup's copy (the default theme named "Default", the unload hint). Every handler reaches the view through a weak handle.
//! Contents: handler — a weak handler over the view; sidebar / results — the sidebar; on_sidebar — its clicks; on — a switch's value; Parts / page — the General page; switch; startup / appearance / performance — its sections; TOP / BOTTOM / flashed — a row that flashes, rounded where it meets its card's edges, and is measured when search opened it.

use std::rc::Rc;

use cue_features::settings::{parts, unload_label, FAMILY, LOGIN, MODE, MODES, OPEN_ON_LAUNCH, PAGES, UNLOAD, UNLOAD_SECS};
use cue_ui::kit::interact::On;
use cue_ui::kit::SelectEvent;
use cue_ui::motion::{play, FLASH};
use cue_ui::settings::grid::CARD_R;
use cue_ui::settings::{
    card, column, families, row, section, stacked, Dropdown, Gallery, Result as Found, Selector, Sidebar, SidebarEvent, Switch,
};
use cue_ui::tokens::fade;
use gpui_kit::base::input::Input;
use gpui_kit::{canvas, div, px, AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window};
use serde_json::{json, Value};

use super::SettingsView;

/// The default family's name as the mockup shows it, in place of "Light / Dark".
const DEFAULT_NAME: &str = "Default";
/// The unload row's hint, as the mockup words it.
const UNLOAD_HINT: &str = "Frees memory; the next use reloads the model";

/// A handler that runs `f` on the view, if it is still there. Inputs: the view's weak handle and what to do. Return: the handler.
fn handler<E: 'static>(
    this: &WeakEntity<SettingsView>,
    f: impl Fn(&mut SettingsView, E, &mut Window, &mut Context<SettingsView>) + 'static,
) -> On<E> {
    let this = this.clone();
    Rc::new(move |e, w, cx| drop(this.update(cx, |v, cx| f(v, e, w, cx))))
}

/// The sidebar: the live field, and while there is a query the results grouped by page with their matches marked. Inputs: the view and its weak handle. Return: the sidebar.
pub fn sidebar(v: &SettingsView, this: &WeakEntity<SettingsView>) -> Sidebar {
    let groups = v.find.querying().then(|| results(v));
    let on = handler(this, on_sidebar);
    Sidebar::new((Input::new(&v.input).into_any_element(), !v.find.query.is_empty()), groups, &v.results, &v.skin, on)
}

/// The results as the sidebar draws them: each group's page, then its settings, the highlighted one marked. Input: the view. Return: the groups.
fn results(v: &SettingsView) -> Vec<Vec<Found>> {
    let query = v.find.query.as_str();
    let mut index = 0;
    let mut found = |label: &str, setting: bool| {
        index += 1;
        Found { parts: parts(label, query).map(SharedString::from), setting, highlighted: index - 1 == v.find.at }
    };
    v.find
        .groups(PAGES)
        .iter()
        .map(|g| std::iter::once(found(g.page.label, false)).chain(g.items.iter().map(|i| found(i.label, true))).collect::<Vec<_>>())
        .collect()
}

/// The sidebar's clicks: a result opens, the clear button empties the field, a press on the field gives it the keyboard. Inputs: the view, the event, the window and the context.
fn on_sidebar(v: &mut SettingsView, event: SidebarEvent, window: &mut Window, cx: &mut Context<SettingsView>) {
    match event {
        SidebarEvent::Clear => v.input.update(cx, |state, cx| state.set_value("", window, cx)),
        SidebarEvent::Focus => v.input.update(cx, |state, cx| state.focus(window, cx)),
        SidebarEvent::Open(i) => {
            if let Some(pick) = cue_features::settings::picks(&v.find.groups(PAGES)).get(i).copied() {
                v.opened(pick, window, cx);
            }
        }
    }
}

/// A value as a switch reads it. Inputs: the view and the key. Return: whether it is on (off when unset).
fn on(v: &SettingsView, key: &str) -> bool {
    v.shown.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// What a page section is built with: the view, its weak handle, the window and the app.
type Parts<'a> = (&'a SettingsView, &'a WeakEntity<SettingsView>, &'a mut Window, &'a mut App);

/// The General page: its three sections, every row flashing when search opened it. Inputs: the view, its weak handle, the window and the app. Return: the page.
pub fn page(v: &SettingsView, this: &WeakEntity<SettingsView>, window: &mut Window, cx: &mut App) -> AnyElement {
    let mut p = (v, this, window, cx);
    column(vec![startup(&mut p), appearance(&mut p), performance(&mut p)]).into_any_element()
}

/// A switch over a boolean key, flipping it. Inputs: the view, its weak handle, the key and the screen-reader name. Return: the switch.
fn switch(v: &SettingsView, this: &WeakEntity<SettingsView>, key: &'static str, label: &'static str) -> Switch {
    let flip = handler(this, move |v, (): (), _, cx| v.choose(key, json!(!on(v, key)), cx));
    Switch::new(key, on(v, key), label, &v.skin, Rc::new(move |w: &mut Window, cx: &mut App| flip((), w, cx)))
}

/// The untitled first section: Launch at Login and Open Settings on Launch. Input: the parts. Return: the section.
fn startup(p: &mut Parts) -> AnyElement {
    let (v, this) = (p.0, p.1);
    let s = &v.skin;
    let login =
        row("Launch at Login", Some("Run quietly in the tray when you sign in".into()), switch(v, this, LOGIN, "Launch at Login"), s);
    let open = row("Open Settings on Launch", None, switch(v, this, OPEN_ON_LAUNCH, "Open Settings on Launch"), s);
    let rows = vec![flashed(v, ("launch-login", TOP), login, p.2, p.3), flashed(v, ("open-on-launch", BOTTOM), open, p.2, p.3)];
    section(None, card(rows, s), s)
}

/// Appearance: the colour mode and the theme gallery (the default family named "Default"). Input: the parts. Return: the section.
fn appearance(p: &mut Parts) -> AnyElement {
    let (v, this) = (p.0, p.1);
    let s = &v.skin;
    let mode = v.shown.get(MODE).and_then(Value::as_str).and_then(|m| MODES.iter().position(|x| *x == m)).unwrap_or(0);
    let options = MODES.iter().map(|m| SharedString::from(*m)).collect();
    let modes =
        Selector::new(MODE, (options, mode), "Color Mode", s, handler(this, |v, i: usize, _, cx| v.choose(MODE, json!(MODES[i]), cx)));
    let mut list = families(s.dark);
    list.iter_mut().filter(|f| f.id == "default").for_each(|f| f.name = DEFAULT_NAME.into());
    let family = v.shown.get(FAMILY).and_then(Value::as_str).unwrap_or("default");
    let chosen = list.iter().position(|f| f.id == family).unwrap_or(0);
    let ids: Vec<SharedString> = list.iter().map(|f| f.id.clone()).collect();
    let pick = handler(this, move |v, i: usize, _, cx| v.choose(FAMILY, json!(ids[i].as_ref()), cx));
    let gallery = Gallery::new(FAMILY, (list, chosen), "Theme", s, pick);
    let mode_row = row("Color Mode", Some("System matches Windows".into()), modes, s);
    let rows = vec![
        flashed(v, ("appearance-mode", TOP), mode_row, p.2, p.3),
        flashed(v, ("theme", BOTTOM), stacked("Theme", gallery, s), p.2, p.3),
    ];
    section(Some("Appearance"), card(rows, s), s)
}

/// Performance: Unload Models When Idle, its delays shown as labels and stored as seconds. Input: the parts. Return: the section.
fn performance(p: &mut Parts) -> AnyElement {
    let (v, this) = (p.0, p.1);
    let s = &v.skin;
    let unload = unload_label(v.shown.get(UNLOAD_SECS).and_then(Value::as_i64));
    let labels = UNLOAD.iter().map(|(l, _)| SharedString::from(*l)).collect();
    let on = handler(this, move |v, e: SelectEvent, _, cx| v.menu_event(e, unload, cx));
    let menu = Dropdown::new(UNLOAD_SECS, labels, (unload, v.menu), "Unload Models When Idle", s, on);
    let unload_row = row("Unload Models When Idle", Some(UNLOAD_HINT.into()), menu, s);
    section(Some("Performance"), card(vec![flashed(v, ("unload-models", TOP | BOTTOM), unload_row, p.2, p.3)], s), s)
}

/// Which of a card's rounded edges a row meets, so its flash takes the card's corners there (GPUI clips to rectangles, INVARIANTS).
const TOP: u8 = 1;
const BOTTOM: u8 = 2;

/// A row that, when search opened it, flashes the selected wash away over 1.2 s (`FLASH`), rounded by `CARD_R` at the card edges it meets, and has its bounds kept so the page scrolls it to the middle. Inputs: the view, the row's id with the card edges it meets (`TOP`, `BOTTOM`), the row, the window and the app. Return: the row.
fn flashed(v: &SettingsView, (id, edges): (&'static str, u8), row: AnyElement, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some((_, count)) = v.flash.filter(|(flashing, _)| *flashing == id) else {
        return row;
    };
    let amount = play(("flash", count as usize), FLASH, window, cx);
    let keep = v.flashed.clone();
    let measure = canvas(move |bounds, _, _| keep.set(Some(bounds)), |_, (), _, _| {}).absolute().size_full();
    let r = |edge: u8| px(if edges & edge != 0 { CARD_R } else { 0.0 });
    div()
        .relative()
        .rounded_tl(r(TOP))
        .rounded_tr(r(TOP))
        .rounded_bl(r(BOTTOM))
        .rounded_br(r(BOTTOM))
        .bg(fade(v.skin.selected, amount))
        .child(measure)
        .child(row)
        .into_any_element()
}
