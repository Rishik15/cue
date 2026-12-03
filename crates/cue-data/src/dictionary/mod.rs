//! File: dictionary/mod.rs
//! Purpose: The dictionary's stored data: the installed pack files, read only, the book that answers a word or a typed prefix from them, and the words the user looked up.
//! Contents: pack — one pack file (`normalize`, `open`, `define`, `language`, `Block` / `Sense`); book — the packs as one book (`Book`, `Entry`, `Hit`, `fold_query`, `clean_query`); words — the Looked Up database; book_tests — the book's tests.

pub mod book;
pub mod pack;
pub mod words;

#[cfg(test)]
mod book_tests;
