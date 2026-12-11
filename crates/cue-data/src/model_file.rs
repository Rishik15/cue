//! File: model_file.rs
//! Purpose: One pinned file Cue downloads (a speech or text model's, a dictionary pack's archive) as the catalogues list it.
//! Contents: ModelFile.

/// A file to download: its name, its exact size in bytes and its SHA-256, which the downloaded bytes must match.
pub struct ModelFile {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}
