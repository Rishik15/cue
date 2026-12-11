//! File: dictionary/catalog.rs
//! Purpose: The dictionary packs Cue offers (one per language, glosses in English): where each is downloaded from, its pinned size and SHA-256, which are installed under a data folder, and the gate every read of a pack holds. Downloading, unpacking and deleting one is `cue_lib`'s `dictionary/catalog.rs`.
//! Contents: Pack / PACKS — the list; GATE / reading — the gate between reading a pack and changing it; DATABASE — a pack's file; root_in — the packs' folder; installed_in — the installed pack files; tests.
//! The gate is one per process: a read takes its reading side (`reading`), whoever swaps or deletes a pack its writing side (`GATE`), after which it drops what readers kept open.

use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard};

use cue_runtime::lock::read_lock;

use super::book::PackFile;
use crate::model_file::ModelFile;

/// One dictionary pack: its id, shown name and summary, where it downloads from, the pinned zip and the unpacked size.
pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub url: &'static str,
    pub file: ModelFile,
    /// Size of the unpacked database, for the free-disk check.
    pub unpacked: u64,
}

/// English from Wiktionary (CC BY-SA 4.0, extracted by kaikki.org), built with `scripts/tools/build-dictionary.mjs` and committed to this repository as `packs/dictionary-en.zip` (not a release). A new build changes its hash, so update the size, SHA-256 and the commit in the URL here when `packs/dictionary-en.zip` is replaced (the URL names a commit, not `main`, so the bytes it serves never change under the hash).
pub const PACKS: &[Pack] = &[Pack {
    id: "dictionary-en",
    name: "English",
    summary: "Meanings, examples and synonyms for 1.3 million words",
    url: "https://raw.githubusercontent.com/Rishik15/cue/a5fad3dfe4f4273045f2f7e1cc8cb59594339edd/packs/dictionary-en.zip",
    file: ModelFile {
        name: "dictionary-en.zip",
        size: 52_299_636,
        sha256: "9de2b5d62116646273ae55c765898a7af32c3ecc4b89512dd7f8604d1911d067",
    },
    unpacked: 202_883_072,
}];

/// Readers (a lookup, a search) on one side, the one change of a pack on the other.
pub static GATE: RwLock<()> = RwLock::new(());

pub const DATABASE: &str = "dictionary.db";

/// Takes the reading side of the gate: held while a pack is opened or queried, so a change waits for it. Return: the guard; drop it when the read is done.
pub fn reading() -> RwLockReadGuard<'static, ()> {
    read_lock(&GATE)
}

/// The dictionary folder under the local data folder `local`. Input: the folder. Return: the path.
pub fn root_in(local: &Path) -> PathBuf {
    local.join("models").join("dictionary")
}

/// Every pack whose database is under the local data folder `local`, as the Book takes them. Input: the folder. Return: each pack's id, name and database file.
pub fn installed_in(local: &Path) -> Vec<PackFile> {
    PACKS
        .iter()
        .map(|p| (p, root_in(local).join(p.id).join(DATABASE)))
        .filter(|(_, f)| f.is_file())
        .map(|(p, f)| (p.id, p.name, f))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{installed_in, root_in, DATABASE, PACKS};

    /// A pack counts as installed only once its database file is in its folder, and is listed with that file.
    #[test]
    fn only_a_pack_with_its_database_is_installed() {
        let local = tempfile::tempdir().expect("dir");
        let folder = root_in(local.path()).join(PACKS[0].id);
        assert!(installed_in(local.path()).is_empty());
        std::fs::create_dir_all(&folder).expect("folder");
        assert!(installed_in(local.path()).is_empty());
        std::fs::write(folder.join(DATABASE), "").expect("database");
        assert_eq!(installed_in(local.path()), [(PACKS[0].id, PACKS[0].name, folder.join(DATABASE))]);
    }
}
