#[cfg(test)]
mod tests;

// TODO: include asset variants in the pakcage. Right now this is not necessarry as I dont't have a
// way of making resonite use them properly, but it will be necessary once that's solved.

use std::{
    error::Error,
    fmt::Display,
    io::Read,
    ops::Deref,
    path::{Path, PathBuf},
};

use config::{get_asset_store_path, get_item_store_path};

use crate::FileCorruptError::{BsonError, JsonError};

#[derive(Debug, PartialEq)]
pub struct ItemAsset {
    pub data: Vec<u8>,
    pub hash: String,
}

impl ItemAsset {
    pub fn get_path(&self) -> Option<PathBuf> {
        get_item_store_path().map(|p| p.join(&self.hash))
    }
}

#[derive(PartialEq)]
pub struct Asset {
    pub data: Vec<u8>,
    pub hash: String,
}

impl std::fmt::Debug for Asset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Asset: {}", self.hash)
    }
}

impl Asset {
    pub fn get_path(&self) -> Option<PathBuf> {
        get_asset_store_path().map(|p| p.join(&self.hash))
    }
}

#[derive(Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub item_asset: ItemAsset,
    pub assets: Vec<Asset>,
}

#[derive(Debug)]
pub enum GetMainItemAssetError {
    ImproperlyCompressed,
    InvalidBson(bson::error::Error),
}

impl Display for GetMainItemAssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBson(e) => write!(f, "Bson in the main asset is invalid: {e}"),
            Self::ImproperlyCompressed => write!(f, "Main asset wasn't proper brson"),
        }
    }
}

impl From<bson::error::Error> for GetMainItemAssetError {
    fn from(value: bson::error::Error) -> Self {
        Self::InvalidBson(value)
    }
}

impl Package {
    pub fn get_main_item_asset_bson(&self) -> Result<bson::Document, GetMainItemAssetError> {
        let asset = std::io::Cursor::new(self.item_asset.data.clone());
        let reader = read_bson_from_brson_bytes(asset)?;
        Ok(bson::Document::from_reader(reader)?)
    }
}

#[derive(Debug)]
pub enum PackageReadError {
    FsError(std::io::Error),
    FileCorrupt(FileCorruptError),
}

#[derive(Debug)]
pub enum FileCorruptError {
    Other,
    ItemAssetMissing,
    ItemAssetBad(GetMainItemAssetError),
    BadItemAssetPath,
    JsonError(serde_json::Error),
    BsonError(bson::error::Error),
    ZipError(zip::result::ZipError),
}

impl Display for FileCorruptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Other => write!(f, "Package was corrupted"),
            Self::ItemAssetMissing => {
                write!(f, "Main item asset defined in the main record is missing")
            }
            Self::ItemAssetBad(e) => write!(f, "Main item asset is corrupted: {e}"),
            Self::BadItemAssetPath => write!(
                f,
                "Path to item asset in main record is improperly formatted"
            ),
            Self::ZipError(e) => write!(f, "Couldn't unzip package: {e}"),
            Self::BsonError(e) => write!(f, "Item file was invalid b(r)son: {e}"),
            Self::JsonError(e) => write!(f, "Main record wasn't valid json: {e}"),
        }
    }
}

impl Display for PackageReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FsError(e) => write!(f, "Error while interacting with file: {e}"),
            Self::FileCorrupt(e) => write!(f, "File is corrupt, {e}"),
        }
    }
}

impl Error for PackageReadError {}

impl From<std::io::Error> for PackageReadError {
    fn from(value: std::io::Error) -> Self {
        PackageReadError::FsError(value)
    }
}

impl From<zip::result::ZipError> for PackageReadError {
    fn from(e: zip::result::ZipError) -> Self {
        PackageReadError::FileCorrupt(FileCorruptError::ZipError(e))
    }
}

impl From<serde_json::Error> for PackageReadError {
    fn from(e: serde_json::Error) -> Self {
        PackageReadError::FileCorrupt(JsonError(e))
    }
}

impl From<GetMainItemAssetError> for FileCorruptError {
    fn from(value: GetMainItemAssetError) -> Self {
        FileCorruptError::ItemAssetBad(value)
    }
}

impl From<GetMainItemAssetError> for PackageReadError {
    fn from(value: GetMainItemAssetError) -> Self {
        PackageReadError::FileCorrupt(FileCorruptError::ItemAssetBad(value))
    }
}

impl From<bson::error::Error> for PackageReadError {
    fn from(e: bson::error::Error) -> Self {
        PackageReadError::FileCorrupt(BsonError(e))
    }
}

pub fn read_package_from_file<P: AsRef<Path>>(path: P) -> Result<Package, PackageReadError> {
    let archive_bytes = std::fs::read(path.as_ref())?;
    let name = path
        .as_ref()
        .file_name()
        .ok_or(PackageReadError::FsError(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Bad file path",
        )))?
        .to_string_lossy()
        .deref()
        .to_string();
    read_package_from_bytes(archive_bytes.as_ref(), name)
}

fn read_bson_from_brson_bytes<R: Read>(
    mut bytes: R,
) -> Result<brotli::Decompressor<R>, GetMainItemAssetError> {
    let mut dummy = [0; 9];
    bytes
        .read_exact(&mut dummy)
        .map_err(|_| GetMainItemAssetError::ImproperlyCompressed)?;
    Ok(brotli::Decompressor::new(bytes, 1024))
}

pub fn read_package_from_bytes(
    archive_bytes: &[u8],
    name: String,
) -> Result<Package, PackageReadError> {
    let cursor = std::io::Cursor::new(archive_bytes);
    let mut archive = zip::ZipArchive::new(cursor)?;
    let mut assets: Vec<Asset> = Vec::new();
    let main_record_file = archive.by_path("/R-Main.record")?;
    let main_record: serde_json::Value = serde_json::from_reader(main_record_file)?;
    let main_asset_hash = main_record
        .get("assetUri")
        .and_then(|v| v.as_str())
        .and_then(|s| s.strip_prefix("packdb:///"))
        .ok_or(PackageReadError::FileCorrupt(FileCorruptError::Other))?;
    let main_asset_path = Path::new("Assets").join(Path::new(main_asset_hash));
    for i in 0..archive.len() {
        let file = archive.by_index(i).unwrap();
        let path = file
            .enclosed_name()
            .ok_or(PackageReadError::FileCorrupt(FileCorruptError::Other))?;
        if path.iter().next().is_some_and(|part| part == "Assets") && file.is_file() {
            let Some(name) = path
                .file_name()
                .map(|f| f.to_string_lossy().deref().to_string())
            else {
                return Err(PackageReadError::FileCorrupt(FileCorruptError::Other));
            };
            #[allow(clippy::unbuffered_bytes)]
            let Ok(asset_data): Result<Vec<u8>, _> = file.bytes().collect() else {
                return Err(PackageReadError::FileCorrupt(FileCorruptError::Other));
            };
            let new_asset = Asset {
                data: asset_data,
                hash: name,
            };
            if path != main_asset_path {
                assets.push(new_asset);
            }
        }
    }
    let main_asset = archive.by_path(main_asset_path)?;
    let package = Package {
        name,
        item_asset: ItemAsset {
            #[allow(clippy::unbuffered_bytes)]
            data: main_asset.bytes().collect::<Result<Vec<u8>, _>>()?,
            hash: main_asset_hash.into(),
        },
        assets,
    };
    package.get_main_item_asset_bson()?; // check if unmodified package has valid bson for main asset
    Ok(package)
}
