//! File: crates/cue-ui/src/settings/grid.rs
//! Purpose: The Settings window's one grid, as the approved Artifact "Cue Settings shell" (step 7) lays it out, measured from its render in Chrome (dip): every left and right edge, height and gap of the shell and the General page is one of these constants or a sum of them, so the code names the line each element sits on.
//! Lines across (x): the sidebar `0..SIDEBAR` (its last dip the hairline); its field `FIELD_M..SIDEBAR-HAIR-FIELD_M` with the magnifier at `FIELD_M+HAIR+FIELD_PAD` and the typed text `FIELD_GAP` after it; the result rows `RESULTS_X..SIDEBAR-HAIR-RESULTS_X`. The page's cards `SIDEBAR+PAGE_X..W-PAGE_X` (`PAGE_X` is Tauri's 14 dip scrollbar gutter, kept on both sides, plus the 16 dip page padding); the page's text column `ROW_PAD` inside a card and its trailing edge `ROW_PAD` inside the card's right edge; hairlines from the text column to the trailing edge. The header: "Cue" at `BAND_PAD`, the arrows from `SIDEBAR+BAND_PAD`, the page name `NAME_GAP` after them, the caption buttons `CAPTION_W` each at the right edge.
//! Lines down (y): the header `0..HEADER` (its last dip the hairline), its text `TITLE_DROP` under the band's centre; the field `FIELD_M` under it; results `RESULTS_TOP` under the field; the page `PAGE_TOP` under the header, sections `SECTION_GAP` apart, a heading `HEADING_GAP` above its card, the page's end `PAGE_BOTTOM` under the last card.
//! Contents: the window; the header; the sidebar's field and results; the page; the rows; the controls; the theme gallery; the menu.

/// The window (dip).
pub const W: f32 = 797.0;
pub const H: f32 = 565.0;
/// A hairline.
pub const HAIR: f32 = 1.0;

/// The header band's height, its side padding (the "Cue" name and the first arrow), one arrow's box, the gap from the arrows to the page name and one caption button's width.
pub const HEADER: f32 = 40.0;
pub const BAND_PAD: f32 = 16.0;
pub const ARROW_W: f32 = 20.0;
pub const ARROW_H: f32 = 28.0;
pub const NAME_GAP: f32 = 12.0;
pub const CAPTION_W: f32 = 45.0;
/// How far under the band's centre the header's text ("Cue" and the page name) sits: the mockup's Chrome puts the 10.5 dip line box on the device pixel below, measured 1 dip under GPUI's centred text (glyph rows of the 2x renders).
pub const TITLE_DROP: f32 = 1.0;

/// The sidebar's width (its hairline included); the search field's margin, height, side padding (inside its 1 dip border), magnifier-to-text gap and corner radius.
pub const SIDEBAR: f32 = 230.0;
pub const FIELD_M: f32 = 12.0;
pub const FIELD_H: f32 = 32.0;
pub const FIELD_PAD: f32 = 10.0;
pub const FIELD_GAP: f32 = 8.0;
pub const FIELD_R: f32 = 8.0;

/// The results: the list's side and bottom padding and its top padding under the field, a row's height, radius and side padding, a setting row's indent, the gap between groups, the icon-to-text gap, and the page and setting tiles' sides.
pub const RESULTS_X: f32 = 8.0;
pub const RESULTS_TOP: f32 = 12.0;
pub const RESULT_H: f32 = 36.0;
pub const RESULT_R: f32 = 8.0;
pub const RESULT_PAD: f32 = 8.0;
pub const RESULT_INDENT: f32 = 20.0;
pub const GROUP_GAP: f32 = 12.0;
pub const TILE: f32 = 20.0;
pub const TILE_SMALL: f32 = 18.0;
pub const TILE_R: f32 = 6.0;
/// A match's mark: its corner radius and height (the font's box in the 18 dip line); the clear button's side; the empty state's side padding.
pub const MARK_R: f32 = 3.0;
pub const MARK_H: f32 = 16.0;
pub const CLEAR: f32 = 16.0;
pub const EMPTY_X: f32 = 10.0;

/// The page: its inset from the content area's sides, its top and bottom padding, the gap between sections and between a heading and its card.
pub const PAGE_X: f32 = 30.0;
pub const PAGE_TOP: f32 = 16.0;
pub const PAGE_BOTTOM: f32 = 24.0;
pub const SECTION_GAP: f32 = 24.0;
pub const HEADING_GAP: f32 = 8.0;
/// A card's corner radius; a row's padding, least height, label-to-hint gap and the gap between its text and its control.
pub const CARD_R: f32 = 12.0;
pub const ROW_PAD: f32 = 12.0;
pub const ROW_MIN: f32 = 44.0;
pub const LABEL_GAP: f32 = 4.0;
pub const CONTROL_GAP: f32 = 24.0;
/// A row label's least width beside its control (above the longest word of any label or hint, "Settings" at 13 is 52): on a row too narrow for it, the control goes under the label, `GALLERY_GAP` below, so no word is ever broken.
pub const LABEL_MIN: f32 = 96.0;

/// The switch: track, padding and knob (the knob travels `SWITCH_W - 2 * SWITCH_PAD - KNOB`).
pub const SWITCH_W: f32 = 28.0;
pub const SWITCH_H: f32 = 16.0;
pub const SWITCH_PAD: f32 = 2.0;
pub const KNOB: f32 = 12.0;

/// The selector and the dropdown button: their height and radius, the selection's inset and radius, the selector well's concentric radius, a segment's side padding and the 1 dip between segments; the button's width, its left and right padding and the menu's.
pub const CONTROL_H: f32 = 28.0;
pub const CONTROL_R: f32 = 6.0;
pub const SEG_INSET: f32 = 4.0;
pub const SEG_R: f32 = 4.0;
pub const SEG_WELL_R: f32 = SEG_R + SEG_INSET;
pub const SEG_PAD: f32 = 12.0;
pub const SEG_GAP: f32 = 1.0;
pub const DROPDOWN_W: f32 = 144.0;
pub const DROPDOWN_LEFT: f32 = 12.0;
pub const DROPDOWN_RIGHT: f32 = 8.0;

/// The menu: its radius and padding, an item's height, radius and side padding, the 1 dip between items and its gap from the button.
pub const MENU_R: f32 = 8.0;
pub const MENU_PAD: f32 = 4.0;
pub const ITEM_H: f32 = 28.0;
pub const ITEM_R: f32 = 4.0;
pub const ITEM_PAD: f32 = 8.0;
pub const ITEM_GAP: f32 = 1.0;
pub const MENU_GAP: f32 = 6.0;

/// The theme gallery: its columns and the gap between them, a tile's least width (the longest name, "Terracotta" at 12 semibold, measures 58) and the gap between rows of tiles (Tauri's `gap-y-5`) when they take more than one, the gap from the row's label down to the tiles (or a control put under its label), a tile's padding and radius, the miniature's radius and aspect (28 by 20 units), and the gap to the tile's name.
pub const TILES: usize = 6;
pub const TILE_GAP: f32 = 8.0;
pub const TILE_MIN: f32 = 64.0;
pub const TILE_ROW_GAP: f32 = 20.0;
pub const GALLERY_GAP: f32 = 12.0;
pub const THEME_PAD: f32 = 4.0;
pub const THEME_R: f32 = 8.0;
pub const MINI_R: f32 = 4.0;
pub const MINI_ASPECT: f32 = 20.0 / 28.0;
pub const NAME_TOP: f32 = 8.0;

/// Type: a label and a control 13 on 18; a hint, a heading and a tile's name 12 on 16.
pub const LABEL: f32 = 13.0;
pub const LABEL_LH: f32 = 18.0;
/// The mockup's label tracking, -0.003 em after every letter (`t-label`). GPUI draws no tracking, so its words are this much wider; a control sized to its words (the selector's segments) takes the mockup's width from it.
pub const TRACK: f32 = -0.003;
pub const HINT: f32 = 12.0;
pub const HINT_LH: f32 = 16.0;
