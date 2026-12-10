# File: scripts/lib/release.ps1
# Purpose: tell whether a release exe (Cue's, or cue-gpui's) is older than the source it is built from, so a harness never runs a stale build after a source sync (ticket 62).
# Contents: $ReleaseSources, $GpuiSources, Get-StaleSource (pure apart from reading file times).

# The folders (cue_lib and the shared crates it is built on), manifests and embedded assets (fonts, icons, menu icons) a release build reads, relative to the repo root. shortcut: Cargo.lock is left out because the release build rewrites it after the exe with the same content; a lock-only change (cargo update) is not caught until Cargo.toml or source changes too. Upgrade: compare the lock's hash recorded at build time.
$ReleaseSources = @("src-tauri/src", "crates/cue-domain", "crates/cue-data", "crates/cue-platform", "crates/cue-process", "crates/cue-runtime", "src", "src-tauri/assets", "src-tauri/icons", "src-tauri/menu-icons", "Cargo.toml", ".cargo", "src-tauri/Cargo.toml", "src-tauri/build.rs", "src-tauri/tauri.conf.json", "package.json", "pnpm-lock.yaml")

# The folders, manifests and embedded files (include_str!/include_bytes!: theme, fonts, tray and menu icons) cue-gpui's release build reads: the GPUI crates and cue_lib (src-tauri, built without the frontend).
$GpuiSources = @("crates", "src-tauri/src", "src/themes.json", "src-tauri/assets", "src-tauri/icons/tray.png", "src-tauri/menu-icons", "Cargo.toml", ".cargo", "src-tauri/Cargo.toml", "src-tauri/build.rs", "src-tauri/tauri.conf.json")

# Finds a source file written after the exe. Inputs: repo root, path of an existing exe, the sources it is built from (default $ReleaseSources). Return: the first newer file's full path, or "" when none is newer.
function Get-StaleSource($root, $exe, $sources = $ReleaseSources) {
  $built = (Get-Item $exe).LastWriteTimeUtc
  foreach ($source in $sources) {
    $path = Join-Path $root $source
    if (-not (Test-Path $path)) { continue }
    $newer = Get-ChildItem $path -Recurse -File | Where-Object { $_.LastWriteTimeUtc -gt $built } | Select-Object -First 1
    if ($newer) { return $newer.FullName }
  }
  ""
}
