//! File: crates/cue-ui/src/kit/notice.rs
//! Purpose: The error notice (WinUI's InfoBar, Artifact v19): a full-width bar with a danger wash and ring, 12 dip corners, the warning icon, a 500 danger title over the whole message (wrapped, at most 52 characters wide), and the action (Retry) outside the text at the right. It reports a failure with its cause and the way out; it never hides the message behind a tooltip.
//! Contents: Notice — the component and its builder; Notice::render.

use gpui_kit::{
    div, px, AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::style::{HINT_WIDTH, SMALL, TITLE};
use crate::glyphs::{icon, Icon};
use crate::tokens::Tokens;

/// An error notice: its title and message, its action button and the tokens.
#[derive(IntoElement)]
pub struct Notice {
    title: SharedString,
    message: SharedString,
    action: Option<AnyElement>,
    tokens: Tokens,
}

impl Notice {
    /// A notice. Input: the title, the message and the tokens. Return: the notice.
    pub fn new(title: impl Into<SharedString>, message: impl Into<SharedString>, tokens: Tokens) -> Self {
        Notice { title: title.into(), message: message.into(), action: None, tokens }
    }

    /// Puts the action (a button) at the right, outside the text. Input: the element. Return: the notice.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for Notice {
    /// The bar: at least 56 high, padding 12 (16 at the left), the icon 1 dip down to sit on the title's line, the text filling the room and the action, whose button is pulled 2 dip up and down so it stays centred on the title.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let t = self.tokens;
        let spoken = format!("{}. {}", self.title, self.message);
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(div().text_size(px(TITLE)).line_height(px(20.0)).font_weight(FontWeight::MEDIUM).text_color(t.danger).child(self.title))
            .child(div().max_w(px(HINT_WIDTH)).text_size(px(SMALL)).line_height(px(16.0)).text_color(t.muted).child(self.message));
        div()
            .id("notice")
            .role(Role::Alert)
            .aria_label(spoken)
            .flex()
            .items_start()
            .gap(px(12.0))
            .min_h(px(56.0))
            .py(px(12.0))
            .pr(px(12.0))
            .pl(px(16.0))
            .rounded(px(12.0))
            .bg(t.danger_wash)
            .border_1()
            .border_color(t.danger_line)
            .child(div().flex_none().mt(px(1.0)).child(icon(Icon::Warning, t.danger)))
            .child(text)
            .children(self.action.map(|a| div().flex_none().my(px(-2.0)).child(a)))
    }
}
