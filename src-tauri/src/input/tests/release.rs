//! File: input/tests/release.rs
//! Purpose: The reducer's release mark through the scripted keyboard: one release per press, at the edge where the last key of that press's chord goes up (main key and every modifier, AltGr's phantom Ctrl and Win included, in any order), never while one is down, not for repeats, latched for a worker that waits later, a reset that is never a release, and overlapping presses each with their own number.
//! Contents: a catalog of four chords; scenario tests.

use std::time::Instant;

use super::noop;
use crate::input::core::{Origin, Verdict};
use crate::input::fake::Fake;
use crate::input::ledger::Slot;
use crate::input::press::{Press, Stop};
use crate::input::{Catalog, Key, Mods, Spec};

const CA: Mods = Mods(Mods::CTRL_L.0 | Mods::ALT_L.0);
const CS: Mods = Mods(Mods::CTRL_L.0 | Mods::SHIFT_L.0);

static SPECS: [Spec; 4] = [
    Spec::press("ca", "Ctrl+Alt+X", (CA, Key::X), noop),
    Spec::press("cs", "Ctrl+Shift+X", (CS, Key::X), noop),
    Spec::press("win", "Win+X", (Mods::WIN_L, Key::X), noop),
    Spec::press("altgr", "AltGr+Y", (Mods::ALT_R, Key::Y), noop),
];

static CAT: Catalog = Catalog { specs: &SPECS, on_escape: &[], on_key_down: &[], typing_wanted: || false, holds_escape: || false };

/// No cancel.
fn none() -> Option<Stop> {
    None
}

/// The presses the effects side was handed, in order.
fn presses(f: &Fake) -> Vec<Press> {
    f.log.lock().unwrap().presses.clone()
}

/// Whether press `p` is marked released.
fn released(f: &Fake, p: &Press) -> bool {
    f.shared.board.release_time(p).is_some()
}

/// Presses `mods` (each bit on its own) then `key`, as the user does. Return: the key's verdict.
fn chord(f: &Fake, mods: Mods, key: Key) -> Verdict {
    (0..9).map(|b| Mods(1 << b)).filter(|m| mods.has(*m)).for_each(|m| {
        f.mod_down(m);
    });
    f.down(key)
}

/// Each chord, released in every order (main key first, a modifier first, a modifier last), is marked released exactly at its last key-up, once.
#[test]
fn one_release_per_press_at_the_last_key_up() {
    for (mods, key) in [(CA, Key::X), (CS, Key::X), (Mods::WIN_L, Key::X)] {
        let bits: Vec<Mods> = (0..9).map(|b| Mods(1 << b)).filter(|m| mods.has(*m)).collect();
        for order in 0..=bits.len() {
            let f = Fake::new(&CAT);
            assert_eq!(chord(&f, mods, key), Verdict::Swallow);
            let p = presses(&f);
            assert_eq!(p.len(), 1, "{mods:?} {key:?}: one press");
            let mut ups: Vec<Slot> = bits.iter().map(|m| Slot::Mod(*m)).collect();
            ups.insert(order, Slot::Key(key));
            let last = ups.pop().unwrap();
            for slot in ups {
                f.edge_from(slot, false, Origin::Physical);
                assert!(!released(&f, &p[0]), "{mods:?} {key:?} order {order}: released while a chord key is down");
            }
            f.edge_from(last, false, Origin::Physical);
            assert!(released(&f, &p[0]), "{mods:?} {key:?} order {order}: not released at the last key-up");
            assert_eq!(f.shared.board.wait_release(&p[0], &none).map(|_| ()), Ok(()), "latched");
        }
    }
}

/// On an AltGr layout the phantom left Ctrl does not change the match (the press is AltGr+Y), but it is a chord key for the release: the press is released only once AltGr, Y and the phantom Ctrl are all up, in either order, and the last of them is the all-up edge (Windows still showing that Ctrl down is forgiven).
#[test]
fn altgr_phantom_ctrl_is_part_of_the_release() {
    for phantom_last in [true, false] {
        let f = Fake::new(&CAT);
        f.edge_from(Slot::Mod(Mods::CTRL_L), true, Origin::Phantom);
        f.mod_down(Mods::ALT_R);
        assert_eq!(f.down(Key::Y), Verdict::Swallow);
        let p = presses(&f);
        assert_eq!(p.len(), 1);
        f.up(Key::Y);
        if phantom_last {
            f.mod_up(Mods::ALT_R);
            assert!(!released(&f, &p[0]), "the phantom Ctrl is still down");
            f.edge_from(Slot::Mod(Mods::CTRL_L), false, Origin::Phantom);
        } else {
            f.edge_from(Slot::Mod(Mods::CTRL_L), false, Origin::Phantom);
            assert!(!released(&f, &p[0]), "AltGr is still down");
            f.mod_up(Mods::ALT_R);
        }
        assert!(released(&f, &p[0]));
        let lagging = if phantom_last { Mods::CTRL_L } else { Mods::ALT_R };
        assert!(f.shared.board.keys_clear(&move || lagging, &|| Mods::NONE));
    }
}

/// Repeats of the main key start no second press and mark nothing; the one release still comes.
#[test]
fn repeats_do_not_emit() {
    let f = Fake::new(&CAT);
    chord(&f, CA, Key::X);
    f.down(Key::X);
    f.down(Key::X);
    let p = presses(&f);
    assert_eq!(p.len(), 1);
    assert!(!released(&f, &p[0]));
    f.up(Key::X);
    f.mod_up(Mods::CTRL_L);
    f.mod_up(Mods::ALT_L);
    assert!(released(&f, &p[0]));
}

/// A session change while the chord is held ends the press's waits as `Reset`; the key-ups that follow mark no release.
#[test]
fn a_reset_gives_reset_not_release() {
    let f = Fake::new(&CAT);
    chord(&f, CA, Key::X);
    let p = presses(&f)[0];
    f.session();
    assert_eq!(f.shared.board.wait_release(&p, &none), Err(Stop::Reset));
    f.up(Key::X);
    f.mod_up(Mods::CTRL_L);
    f.mod_up(Mods::ALT_L);
    assert!(!released(&f, &p));
    assert_eq!(f.shared.board.wait_release(&p, &none), Err(Stop::Reset));
}

/// A full effect queue (overflow) is a reset too.
#[test]
fn an_overflow_is_a_reset() {
    let f = Fake::new(&CAT);
    chord(&f, CA, Key::X);
    let p = presses(&f)[0];
    f.refuse(true);
    f.down(Key::Escape);
    f.refuse(false);
    assert_eq!(f.shared.board.wait_release(&p, &none), Err(Stop::Reset));
}

/// Two presses that overlap (Ctrl+Alt+X, then Ctrl+Shift+X with Ctrl still held) get their own numbers; each is released when its own keys are up.
#[test]
fn overlapping_presses_each_get_their_own_release() {
    let f = Fake::new(&CAT);
    chord(&f, CA, Key::X);
    f.up(Key::X);
    f.mod_up(Mods::ALT_L);
    f.mod_down(Mods::SHIFT_L);
    f.down(Key::X);
    let p = presses(&f);
    assert_eq!(p.len(), 2);
    assert_ne!(p[0].id, p[1].id);
    assert!(p[0].at <= Instant::now());
    f.up(Key::X);
    f.mod_up(Mods::SHIFT_L);
    assert!(!released(&f, &p[0]) && !released(&f, &p[1]), "Ctrl is still down for both");
    f.mod_up(Mods::CTRL_L);
    assert!(released(&f, &p[0]) && released(&f, &p[1]));
}

/// The last modifier going up marks an all-up edge that a held-modifier wait goes on after.
#[test]
fn the_last_modifier_up_wakes_the_modifier_check() {
    let f = Fake::new(&CAT);
    chord(&f, CA, Key::X);
    let p = presses(&f)[0];
    f.up(Key::X);
    f.mod_up(Mods::CTRL_L);
    let board = &f.shared.board;
    std::thread::scope(|s| {
        let waiter = s.spawn(|| board.wait_keys_up(&p, &|| Mods::ALT_L, &|| Mods::NONE, &none));
        std::thread::sleep(std::time::Duration::from_millis(30));
        f.mod_up(Mods::ALT_L);
        assert_eq!(waiter.join().unwrap(), Ok(()));
    });
}
