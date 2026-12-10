//! File: random.rs
//! Purpose: The one source of unguessable names and keys: the text engine's API key and the name of the pipe to a window's process.
//! Contents: random_key — 24 random bytes as hex.

/// 24 random bytes from the OS as hex. Return: the key, or the OS's reason when it gave no random numbers.
pub fn random_key() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
