use std::path::PathBuf;

use consts::APPNAME;

/// Returns the application's data directory, creating it if needed.
///
/// Likely paths:
/// - Linux: `~/.local/share/ground-storage`
/// - Windows: `C:\Users\<user>\AppData\Local\ground-storage`
pub fn get_data_path() -> Option<PathBuf> {
    let path = platform_dirs::AppDirs::new(Some(APPNAME), true)?.data_dir;
    if !std::fs::exists(&path)
        .inspect_err(|e| eprintln!("{e}"))
        .ok()?
    {
        std::fs::create_dir_all(&path)
            .inspect_err(|e| eprintln!("{e}"))
            .ok()?
    };
    Some(path)
}

/// Returns the asset store path, creating it if needed.
///
/// Likely paths:
/// - Linux: `~/.local/share/ground-storage/assets`
/// - Windows: `C:\Users\<user>\AppData\Local\ground-storage\assets`
pub fn get_asset_store_path() -> Option<PathBuf> {
    let path = get_data_path()?;
    let path = path.join("assets");
    if !std::fs::exists(&path)
        .inspect_err(|e| eprintln!("{e}"))
        .ok()?
    {
        std::fs::create_dir_all(&path)
            .inspect_err(|e| eprintln!("{e}"))
            .ok()?
    };
    Some(path)
}

/// Returns the item store path, creating it if needed.
///
/// Likely paths:
/// - Linux: `~/.local/share/ground-storage/items`
/// - Windows: `C:\Users\<user>\AppData\Local\ground-storage\items`
pub fn get_item_store_path() -> Option<PathBuf> {
    let path = get_data_path()?;
    let path = path.join("items");
    if !std::fs::exists(&path)
        .inspect_err(|e| eprintln!("{e}"))
        .ok()?
    {
        std::fs::create_dir_all(&path)
            .inspect_err(|e| eprintln!("{e}"))
            .ok()?
    };
    Some(path)
}

/// Returns the export path, creating it if needed.
///
/// Likely paths:
/// - Linux: `~/.local/share/ground-storage/export`
/// - Windows: `C:\Users\<user>\AppData\Local\ground-storage\export`
pub fn get_export_path() -> Option<PathBuf> {
    let path = get_data_path()?.join("export");
    if !std::fs::exists(&path)
        .inspect_err(|e| eprintln!("{e}"))
        .ok()?
    {
        std::fs::create_dir_all(&path)
            .inspect_err(|e| eprintln!("{e}"))
            .ok()?
    }
    Some(path)
}

/// Returns the upload watch directory, creating it if needed.
///
/// Likely paths:
/// - Linux: `~/Documents/ground-storage upload`
/// - Windows: `C:\Users\<user>\Documents\ground-storage upload`
pub fn get_upload_watch_dir() -> Option<PathBuf> {
    let path = platform_dirs::UserDirs::new()
        .map(|v| v.document_dir.join(format!("{} upload", APPNAME)))?;
    if !std::fs::exists(&path)
        .inspect_err(|e| eprintln!("{e}"))
        .ok()?
    {
        std::fs::create_dir_all(&path)
            .inspect_err(|e| eprintln!("{e}"))
            .ok()?
    }
    Some(path)
}
