//! File: dictionary/mod.rs
//! Purpose: The dictionary's stored data: the installed pack files, read only, the list of packs Cue offers with the gate on reading them, the book that answers a word or a typed prefix from them, what a Lookup shows for a selection, and the words the user looked up.
//! Contents: pack — one pack file (`normalize`, `open`, `define`, `language`, `Block` / `Sense`); book — the packs as one book (`Book`, `Entry`, `Hit`, `fold_query`, `clean_query`); catalog — the packs offered and installed (`PACKS`, `installed_in`) and the gate (`reading`); decide — the Card, the Search window or a Notice (`decide`, `Decision`); words — the Looked Up database; looked_up — adding an Entry to it and the Recent words; book_tests — the book's tests.

pub mod book;
pub mod catalog;
pub mod decide;
pub mod looked_up;
pub mod pack;
pub mod words;

#[cfg(test)]
mod book_tests;
