//! File: crates/cue-ui/src/settings/mod.rs
//! Purpose: The Settings window's presentation (Artifact "Cue Settings shell", step 7): its grid, its skin per theme, the shell (header over the sidebar and the scrolling page) and the controls of its pages, each a GPUI element built from typed values that reports through the kit's `On` handlers. It holds no state and reads no setting.
//! Contents: the modules and their re-exports; text_width — a word's laid-out width; shell — the window's frame around a sidebar and a page.

mod dropdown;
mod gallery;
pub mod grid;
mod header;
mod page;
mod selector;
mod sidebar;
mod skin;
mod surface;
mod switch;

pub use dropdown::Dropdown;
pub use gallery::{families, Family, Gallery};
pub use header::{Event as HeaderEvent, Header};
pub use page::{card, column, row, section, stacked};
pub use selector::Selector;
pub use sidebar::{Event as SidebarEvent, Result, Sidebar};
pub use skin::{skin, Skin};
pub use switch::Switch;

use gpui_kit::{
    div, font, px, AnyElement, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, TextRun, Window,
};

use crate::kit::scrollbar;

/// The family every part of the window is set in.
const FONT: &str = "Inter";

/// How wide a word is laid out in Inter at a size and weight, as the window will draw it. Input: the word, the size and weight, and the window. Return: the width in dip.
pub fn text_width(text: &SharedString, size: f32, weight: FontWeight, window: &Window) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: gpui_kit::Font { weight, ..font(FONT) },
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(window.text_system().layout_line(text.as_str(), px(size), &[run], None).width)
}

/// The window's frame: the header over the sidebar and the page, the page scrolling under the one scrollbar, set in Inter on the window colour. Input: the header, the sidebar, the page, the page's scroll handle and the skin. Return: the frame.
pub fn shell(header: impl IntoElement, sidebar: impl IntoElement, page: AnyElement, scroll: &ScrollHandle, s: &Skin) -> Div {
    let content = div().id("page").size_full().overflow_y_scroll().track_scroll(scroll).child(page);
    let main = div().relative().flex_1().min_w_0().h_full().child(content).child(scrollbar("page-bar", scroll, s.scrollbar));
    div()
        .size_full()
        .flex()
        .flex_col()
        .font_family(FONT)
        .bg(s.bg)
        .text_color(s.ink)
        .child(header)
        .child(div().flex().flex_1().min_h_0().child(sidebar).child(main))
}
