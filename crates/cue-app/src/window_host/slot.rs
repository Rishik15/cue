//! File: crates/cue-app/src/window_host/slot.rs
//! Purpose: The WindowHost's decisions, free of GPUI and Win32 so they are tested on their own: what a window is (`WindowSpec`: its physical bounds from cue_domain's placement, its monitor, the window that must stay in front, how it activates and what closes it), the one window up under its generation (`Slot`), which callbacks may act on it (a stale generation never touches a replacement), whether its no-activate set-up held, whether it may be revealed, when its close may fade it out first and who gets the keyboard then, what a keyboard change or Tauri's focus request does under its close policy, and which display is the anchor's physical monitor.
//! Contents: Activation, ClosePolicy, WindowSpec (card / search / ordinary / set_up); Stage / Up — the window up and how far along it is; Focus — what a keyboard change asks; Slot (with `cue_domain::blur::Focus` as `Held`) — put / take / take_if / take_where / keep_watch / revealable / revealed / leave / leaving / end_late / paint / opacity / focus / took; hand_back — a closing window lets go of the keyboard; on_monitor; tests.

use cue_domain::blur::Focus as Held;
use cue_domain::geometry::Rect;
use cue_domain::selection::{hands_back, Target};
use cue_platform::FrontWatch;
use gpui_kit::{Bounds, Pixels, Task};

/// How a window is brought up: never activated, even by a click (`WS_EX_NOACTIVATE` and `MA_NOACTIVATE`), or raised to take the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    NoActivate,
    Foreground,
}

/// What closes a window besides an explicit close: cue_platform's click-away watch, which must be running before it is revealed, or losing the keyboard once it held it (ADR 0023; its click-away watch starts once it has the keyboard); an ordinary window only by its own close button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosePolicy {
    ClickAway,
    FocusLeaves,
    Own,
}

/// A window to build: its bounds in physical pixels (already resolved by cue_domain's placement), the work area and scale of the anchor's monitor, the window that must still be in front when it is revealed (0: not judged), its activation and its close policy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSpec {
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f32,
    pub source: isize,
    pub activation: Activation,
    pub close: ClosePolicy,
}

impl WindowSpec {
    /// A Card: never activated, closed by the click-away watch. Input: the bounds, the monitor's work area and scale, and the word's window. Return: the spec.
    pub fn card(bounds: Rect, (work, scale): (Rect, f32), source: isize) -> Self {
        WindowSpec { bounds, work, scale, source, activation: Activation::NoActivate, close: ClosePolicy::ClickAway }
    }

    /// The Search window: raised to take the keyboard, closed when it loses it. Input: as `card`. Return: the spec.
    pub fn search(bounds: Rect, (work, scale): (Rect, f32), source: isize) -> Self {
        WindowSpec { bounds, work, scale, source, activation: Activation::Foreground, close: ClosePolicy::FocusLeaves }
    }

    /// A window that places, shows and closes itself (the dev Kit's), so only its close policy says anything. Return: the spec.
    pub fn ordinary() -> Self {
        let none = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        WindowSpec { bounds: none, work: none, scale: 1.0, source: 0, activation: Activation::Foreground, close: ClosePolicy::Own }
    }

    /// Whether a window of this spec may go on once built: a no-activate window only when `no_activate` made it so (else a click would activate it and take the keyboard); a foreground window never asks. Input: the no-activate set-up. Return: the answer.
    pub fn set_up(&self, no_activate: impl FnOnce() -> bool) -> bool {
        self.activation != Activation::NoActivate || no_activate()
    }
}

/// How far along a window is: built and not shown, shown, or fading out on its way to being destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Hidden,
    Shown,
    Leaving,
}

/// The window up: its handle, its generation (the number of the open that built it), its spec, its click-away watch (dropping it removes the hooks), its stage, the window it was revealed over, with its process and thread then, the opacity its picture was last drawn at (until it is drawn, that of the fading window it replaced), whether Windows fades it, and, on its way out, the task that ends it when its fade is not drawn (dropped, so cancelled, with the window).
pub struct Up<W> {
    pub window: W,
    pub id: u64,
    pub spec: WindowSpec,
    pub watch: Option<FrontWatch>,
    pub stage: Stage,
    pub back: Target,
    pub opacity: f32,
    pub fades: bool,
    pub late: Option<Task<()>>,
}

impl<W> Up<W> {
    /// A window just built: hidden, no watch. Input: its handle, generation and spec. Return: the entry.
    pub fn new(window: W, id: u64, spec: WindowSpec) -> Self {
        Up { window, id, spec, watch: None, stage: Stage::Hidden, back: Target::NONE, opacity: 0.0, fades: true, late: None }
    }
}

/// What a keyboard change of a window asks of its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Keep,
    First,
    Close,
}

/// The one window up, if any, and which generation has held the keyboard (Tauri's `Focus`, keyed by generation, so a new window starts unmarked). Every callback names a generation, and only the window of that generation answers it.
pub struct Slot<W> {
    up: Option<Up<W>>,
    held: Held,
}

impl<W> Default for Slot<W> {
    /// No window up.
    fn default() -> Self {
        Slot { up: None, held: Held::new() }
    }
}

impl<W> Slot<W> {
    /// Makes `up` the window up; one that replaces a window on its way out fades in from where that one's picture was. Input: the entry. Return: the window it replaced, for the caller to destroy.
    pub fn put(&mut self, mut up: Up<W>) -> Option<Up<W>> {
        if let Some(old) = self.up.as_ref().filter(|old| old.stage == Stage::Leaving) {
            up.opacity = old.opacity;
        }
        self.up.replace(up)
    }

    /// Takes the window up. Return: it, None when none is.
    pub fn take(&mut self) -> Option<Up<W>> {
        self.up.take()
    }

    /// Takes the window up only when it is generation `id`: a late close of an older window does nothing. Input: the generation. Return: the window taken.
    pub fn take_if(&mut self, id: u64) -> Option<Up<W>> {
        self.up.take_if(|u| u.id == id)
    }

    /// Takes the window up when its handle matches (the system destroyed it). Input: the match. Return: the window taken.
    pub fn take_where(&mut self, is: impl Fn(&W) -> bool) -> Option<Up<W>> {
        self.up.take_if(|u| is(&u.window))
    }

    /// Keeps a click-away watch for window `id`; a watch for a window no longer up is dropped at once, ending its hooks. Input: the generation and the watch. Return: whether it was kept.
    pub fn keep_watch(&mut self, id: u64, watch: FrontWatch) -> bool {
        match self.up.as_mut().filter(|u| u.id == id) {
            Some(up) => up.watch.replace(watch).is_none(),
            None => false,
        }
    }

    /// What revealing window `id` needs: the window that must still be in front. None for a stale generation, or for a click-away window without its watch (it would stay up through clicks elsewhere). Input: the generation. Return: it.
    pub fn revealable(&self, id: u64) -> Option<isize> {
        let up = self.up.as_ref().filter(|u| u.id == id)?;
        let watched = up.spec.close != ClosePolicy::ClickAway || up.watch.is_some();
        watched.then_some(up.spec.source)
    }

    /// Marks window `id` as shown. Input: the generation and the window it was shown over, with its owner.
    pub fn revealed(&mut self, id: u64, back: Target) {
        if let Some(up) = self.up.as_mut().filter(|u| u.id == id) {
            (up.stage, up.back) = (Stage::Shown, back);
        }
    }

    /// Starts window `id`'s way out when it is on the screen: its click-away watch ends and no focus change acts on it any more; it is destroyed later (`take_if`). Input: the generation. Return: its handle and the window it was revealed over, which gets the keyboard back; None when there is nothing on the screen to fade (a stale generation, a window never revealed, an ordinary one that shows itself, one Windows does not fade).
    pub fn leave(&mut self, id: u64) -> Option<(W, Target)>
    where
        W: Copy,
    {
        let up = self.up.as_mut().filter(|u| u.id == id && u.stage == Stage::Shown && u.fades)?;
        up.stage = Stage::Leaving;
        up.watch = None;
        Some((up.window, std::mem::take(&mut up.back)))
    }

    /// Whether window `id` is on its way out. Input: the generation. Return: the answer.
    pub fn leaving(&self, id: u64) -> bool {
        self.up.as_ref().is_some_and(|u| u.id == id && u.stage == Stage::Leaving)
    }

    /// Keeps the task that ends window `id` when its fade is not drawn, for as long as the window is up; for one no longer up it is dropped at once. Input: the generation and the task.
    pub fn end_late(&mut self, id: u64, late: Task<()>) {
        if let Some(up) = self.up.as_mut().filter(|u| u.id == id) {
            up.late = Some(late);
        }
    }

    /// Draws window `id`'s picture at an opacity and notes it only when Windows took it. Once Windows refuses, the window fades no more: one coming up is made opaque, so it is never an invisible window with the keyboard, and one on its way out is over. Input: the generation, the opacity, what fades the window and what makes it opaque. Return: false when the window must end now.
    pub fn paint(&mut self, id: u64, opacity: f32, fade: impl FnOnce(f32) -> bool, opaque: impl FnOnce() -> bool) -> bool {
        let Some(up) = self.up.as_mut().filter(|u| u.id == id && u.fades) else {
            return true;
        };
        up.fades = fade(opacity);
        if up.fades {
            up.opacity = opacity;
            return true;
        }
        if up.stage == Stage::Leaving || !opaque() {
            return false;
        }
        up.opacity = 1.0;
        true
    }

    /// The opacity window `id` was last drawn at, or fades in from. Input: the generation. Return: it, 0 for a window no longer up.
    pub fn opacity(&self, id: u64) -> f32 {
        self.up.as_ref().filter(|u| u.id == id).map_or(0.0, |u| u.opacity)
    }

    /// Window `id` took or lost the keyboard: the first take while it is in front is its first real one (Cue is told, the click-away watch starts); active but not in front is a raise Windows refused, so it changes nothing and a later real take is still the first; a loss closes a focus-leaves window under Tauri's blur rule (`Focus::lost`: only after it held the keyboard and once it is no longer in front, so a passing loss while Windows settles the raise keeps it). A stale generation and a window on its way out are ignored. Input: the generation, whether it is active now and whether it is in front. Return: what to do.
    pub fn focus(&mut self, id: u64, active: bool, in_front: bool) -> Focus {
        let Some(close) = self.up.as_ref().filter(|u| u.id == id && u.stage != Stage::Leaving).map(|u| u.spec.close) else {
            return Focus::Keep;
        };
        if active {
            if !in_front || self.held.held(id) {
                return Focus::Keep;
            }
            self.held.gained(id);
            return Focus::First;
        }
        if close == ClosePolicy::FocusLeaves && self.held.lost(id, in_front) {
            Focus::Close
        } else {
            Focus::Keep
        }
    }

    /// Tauri's `focus_window` answered for window `id`: when it took the keyboard, as a take (`focus`: the first asks for the click-away watch and marks it held); when it did not, the window stays, as Tauri's (`focus_window(h) || set_focus().is_ok()` never fails in practice) and its own activation event marks it held later. A stale generation is ignored. Input: the generation and whether the window took the keyboard. Return: what to do.
    pub fn took(&mut self, id: u64, took: bool) -> Focus {
        match (self.up.as_ref().is_some_and(|u| u.id == id), took) {
            (false, _) => Focus::Keep,
            (true, true) => self.focus(id, true, true),
            (true, false) => Focus::Keep,
        }
    }
}

/// Ends a closing window's input: the window it was revealed over gets the keyboard back, only from the window in front and only while its handle still names the same process and thread (the strip's rule, `hands_back`), and no key or pointer reaches the closing one. Input: the closing window, the one to give back to as it was and as its handle is owned now, what reads the window in front, the raise and the disable. Return: false when the closing window still is in front (nothing to give back to, or Windows refused), so only destroying it ends that.
pub fn hand_back(
    closing: isize,
    back: &Target,
    now: &Target,
    front: impl Fn() -> isize,
    raise: impl FnOnce(isize),
    disable: impl FnOnce(),
) -> bool {
    if hands_back(closing, front(), back, now) {
        raise(back.window);
    }
    disable();
    front() != closing
}

/// Whether a display is the anchor's physical monitor: its work area, in its own logical pixels, is the anchor's physical work area at the anchor's scale. Logical rectangles of displays at different scales can overlap, so a point is never compared across them. Input: the display's work area, the anchor's work area and scale. Return: the answer.
pub fn on_monitor(visible: Bounds<Pixels>, work: Rect, scale: f32) -> bool {
    let near = |logical: Pixels, physical: i32| (f32::from(logical) * scale - physical as f32).abs() < 1.0;
    let (o, s) = (visible.origin, visible.size);
    near(o.x, work.left) && near(o.y, work.top) && near(o.x + s.width, work.right) && near(o.y + s.height, work.bottom)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::Instant;

    use super::{hand_back, on_monitor, Activation, Focus, Slot, Target, Up, WindowSpec};
    use cue_domain::geometry::Rect;
    use cue_domain::placement::Anchor;
    use cue_features::dictionary::Window;
    use gpui_kit::{point, px, size, Bounds, Pixels};

    const R: Rect = Rect { left: 0, top: 0, right: 10, bottom: 10 };

    /// A slot with Search window `id` up (handle `id` too).
    fn search_up(id: u64) -> Slot<u64> {
        let mut slot = Slot::default();
        slot.put(Up::new(id, id, WindowSpec::search(R, (R, 1.0), 7)));
        slot
    }

    /// The app window 7 of a process and its thread 9. Input: the process.
    fn app(pid: u32) -> Target {
        Target { window: 7, pid, thread: 9, ..Target::default() }
    }

    /// A display's work area in its own logical pixels: the physical one divided by its scale, as GPUI's Windows display does.
    fn logical(r: Rect, scale: f32) -> Bounds<Pixels> {
        let at = |v: i32| px(v as f32 / scale);
        Bounds::new(point(at(r.left), at(r.top)), size(at(r.right - r.left), at(r.bottom - r.top)))
    }

    /// A late close of an older window never takes the replacement; its own generation does.
    #[test]
    fn a_stale_close_never_closes_the_replacement() {
        let mut slot = search_up(2);
        assert!(slot.take_if(1).is_none());
        assert_eq!(slot.take_if(2).map(|u| u.id), Some(2));
        assert!(slot.take_if(2).is_none());
    }

    /// A focus change of an older window does nothing; the open one's first take asks for its watch once.
    #[test]
    fn a_stale_focus_is_ignored() {
        let mut slot = search_up(2);
        assert_eq!(slot.focus(1, false, false), Focus::Keep);
        assert_eq!(slot.focus(2, true, true), Focus::First);
        assert_eq!(slot.focus(2, true, true), Focus::Keep);
        assert_eq!(slot.focus(1, false, false), Focus::Keep);
    }

    /// Only a window on the screen fades out, once; on its way out it answers no focus change, and a replacement takes its place at once.
    #[test]
    fn only_a_shown_window_leaves_and_then_ignores_focus() {
        let mut slot = search_up(3);
        assert_eq!(slot.leave(3), None);
        slot.revealed(3, app(1));
        assert_eq!(slot.focus(3, true, true), Focus::First);
        assert_eq!((slot.leave(2), slot.leaving(3)), (None, false));
        assert_eq!(slot.leave(3), Some((3, app(1))));
        assert_eq!((slot.leave(3), slot.leaving(3)), (None, true));
        assert_eq!(slot.focus(3, false, false), Focus::Keep);
        assert_eq!(slot.put(Up::new(4, 4, WindowSpec::search(R, (R, 1.0), 7))).map(|u| u.id), Some(3));
        assert!(!slot.leaving(4));
    }

    /// Opened again while it fades out, the window's replacement starts from the opacity the old picture had; one that replaces a window that was not closing, or opens on an empty desktop, starts from nothing.
    #[test]
    fn a_reopen_starts_from_the_fading_opacity() {
        let up = |id| Up::new(id, id, WindowSpec::search(R, (R, 1.0), 7));
        let mut slot = search_up(3);
        slot.revealed(3, Target::NONE);
        slot.paint(3, 1.0, |_| true, || true);
        slot.leave(3);
        slot.paint(3, 0.4, |_| true, || true);
        slot.paint(2, 0.9, |_| true, || true);
        assert_eq!(slot.opacity(3), 0.4);
        slot.put(up(4));
        assert_eq!((slot.opacity(3), slot.opacity(4)), (0.0, 0.4));
        slot.put(up(5));
        assert_eq!(slot.opacity(5), 0.0);
    }

    /// Windows refuses to fade: a window coming up is made opaque, asked once, and has nothing to fade when it closes; one that cannot be made opaque ends, and so does one on its way out, whose opacity stays the one last drawn.
    #[test]
    fn a_refused_fade_never_leaves_an_invisible_window() {
        for (leaving, opaque, want) in [(false, true, (true, 1.0)), (false, false, (false, 0.4)), (true, true, (false, 0.4))] {
            let mut slot = search_up(3);
            slot.revealed(3, Target::NONE);
            assert!(slot.paint(3, 0.4, |_| true, || unreachable!("it fades")));
            if leaving {
                slot.leave(3);
            }
            let stays = slot.paint(3, 0.6, |_| false, || opaque);
            assert_eq!((stays, slot.opacity(3)), want, "leaving {leaving}, opaque {opaque}");
            assert!(slot.paint(3, 0.7, |_| unreachable!("refused before"), || unreachable!("refused before")));
            assert_eq!(slot.leave(3), None);
        }
    }

    /// A closing window in front raises the app it was shown over and may fade; with no app, one whose handle another process took, or a raise Windows refuses, it still is in front and may not; one that lost the front raises nothing. Its input ends every time.
    #[test]
    fn a_closing_window_hands_back_to_the_same_app_only() {
        let cases = [
            ("same app", 3, app(1), app(1), true, (vec![7], true)),
            ("refused raise", 3, app(1), app(1), false, (vec![7], false)),
            ("reused handle", 3, app(1), app(2), true, (vec![], false)),
            ("no app", 3, Target::NONE, Target::NONE, true, (vec![], false)),
            ("not in front", 5, app(1), app(1), true, (vec![], true)),
        ];
        for (case, in_front, back, now, granted, want) in cases {
            let (front, raised, disabled) = (Cell::new(in_front), RefCell::new(Vec::new()), Cell::new(false));
            let raise = |window| {
                raised.borrow_mut().push(window);
                if granted {
                    front.set(window);
                }
            };
            let let_go = hand_back(3, &back, &now, || front.get(), raise, || disabled.set(true));
            assert_eq!((raised.take(), let_go), want, "{case}");
            assert!(disabled.get(), "{case}");
        }
    }

    /// Losing the keyboard closes the Search window only after it held it and once it is no longer in front.
    #[test]
    fn focus_leaves_closes_only_after_held_and_out_of_front() {
        let mut slot = search_up(3);
        assert_eq!(slot.focus(3, false, false), Focus::Keep);
        slot.focus(3, true, true);
        assert_eq!(slot.focus(3, false, true), Focus::Keep);
        assert_eq!(slot.focus(3, false, false), Focus::Close);
    }

    /// Windows refused the raise, so the window is active but not in front: Cue is not told it has the keyboard, and Escape still closes the Search window; the later real take tells it, once, and Escape is the window's own.
    #[test]
    fn an_activation_out_of_front_leaves_escape_to_cue() {
        let (mut slot, mut cue) = (search_up(3), Window::default());
        cue.opened(3, Instant::now());
        cue.decided(None, Anchor { lines: Vec::new(), work: R, scale: 1.0, source: "none", ms: 0 }, (false, 7), Instant::now());
        let mut told = 0;
        for (active, in_front, reads_escape) in
            [(true, false, false), (false, false, false), (true, false, false), (true, true, true), (true, true, true)]
        {
            match slot.focus(3, active, in_front) {
                Focus::First => {
                    told += 1;
                    cue.focused(3);
                }
                answer => assert_eq!(answer, Focus::Keep),
            }
            assert_eq!(cue.reads_escape(), reads_escape, "active {active}, in front {in_front}");
        }
        assert_eq!(told, 1);
    }

    /// A Card is never closed by focus (it never holds the keyboard; its watch closes it) and is not revealed before its watch runs.
    #[test]
    fn a_card_needs_its_watch_and_ignores_focus() {
        let mut slot = Slot::default();
        slot.put(Up::new(0_u64, 4, WindowSpec::card(R, (R, 1.0), 9)));
        assert_eq!(slot.revealable(4), None);
        slot.focus(4, true, true);
        assert_eq!(slot.focus(4, false, false), Focus::Keep);
        assert_eq!(search_up(5).revealable(5), Some(7));
        assert_eq!(search_up(5).revealable(4), None);
    }

    /// Tauri's focus answer: a refusal closes the window up, a take asks for the watch once (an activation seen first leaves Keep), and an answer for an older window does nothing.
    #[test]
    fn the_focus_answer_is_generation_checked() {
        let mut slot = search_up(8);
        assert_eq!(slot.took(7, false), Focus::Keep);
        assert_eq!(slot.took(7, true), Focus::Keep);
        assert_eq!(slot.took(8, false), Focus::Keep);
        assert_eq!(slot.took(8, true), Focus::First);
        assert_eq!(slot.took(8, true), Focus::Keep);
        let mut seen = search_up(9);
        assert_eq!(seen.focus(9, true, true), Focus::First);
        assert_eq!(seen.took(9, true), Focus::Keep);
    }

    /// A Card goes on only when its no-activate set-up held; the Search window never asks for it.
    #[test]
    fn a_card_without_no_activate_is_refused() {
        let card = WindowSpec::card(R, (R, 1.0), 9);
        assert!(!card.set_up(|| false));
        assert!(card.set_up(|| true));
        assert!(WindowSpec::search(R, (R, 1.0), 9).set_up(|| unreachable!("a foreground window is not made no-activate")));
        assert_eq!(WindowSpec::search(R, (R, 1.0), 9).activation, Activation::Foreground);
    }

    /// The system destroying the window takes it by handle; another handle leaves it.
    #[test]
    fn the_system_close_matches_by_handle() {
        let mut slot = search_up(6);
        assert!(slot.take_where(|w| *w == 5).is_none());
        assert!(slot.take_where(|w| *w == 6).is_some());
        assert!(slot.take().is_none());
    }

    /// Mixed DPI: a 100% primary (0..1920) and a 200% secondary to its right (1920..4480), whose logical rectangle (960..2240) overlaps the primary's. An anchor on the secondary picks the secondary only.
    #[test]
    fn overlapping_logical_rects_pick_the_physical_monitor() {
        let primary = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let secondary = Rect { left: 1920, top: 0, right: 4480, bottom: 1400 };
        assert!(logical(primary, 1.0).contains(&point(px(1300.0), px(300.0))));
        assert!(logical(secondary, 2.0).contains(&point(px(1300.0), px(300.0))));
        assert!(on_monitor(logical(secondary, 2.0), secondary, 2.0));
        assert!(!on_monitor(logical(primary, 1.0), secondary, 2.0));
        assert!(on_monitor(logical(primary, 1.0), primary, 1.0));
        assert!(!on_monitor(logical(secondary, 2.0), primary, 1.0));
    }

    /// Monitors left of and above the primary (negative coordinates) at 100%, 150% and 200% each match only themselves, despite fractional rounding.
    #[test]
    fn negative_coordinates_at_each_scale() {
        let monitors = [
            (Rect { left: -1920, top: 0, right: 0, bottom: 1040 }, 1.0),
            (Rect { left: -2561, top: -1440, right: -1, bottom: -47 }, 1.5),
            (Rect { left: -3840, top: 1080, right: -1, bottom: 3200 }, 2.0),
        ];
        for (i, (work, scale)) in monitors.iter().enumerate() {
            for (j, (other, other_scale)) in monitors.iter().enumerate() {
                assert_eq!(on_monitor(logical(*other, *other_scale), *work, *scale), i == j, "monitor {i} against {j}");
            }
        }
    }
}
