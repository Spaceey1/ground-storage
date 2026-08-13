use std::path::PathBuf;

use consts::APPNAME;

pub fn get_asset_store_path() -> Option<PathBuf> {
    let path = platform_dirs::AppDirs::new(Some(APPNAME), true)?
        .data_dir
        .join("assets");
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
