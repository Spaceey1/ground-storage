use std::path::PathBuf;

use consts::APPNAME;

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
