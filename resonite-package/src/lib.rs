#[cfg(test)]
mod tests;

// TODO: include asset variants in the package. Right now this is not necessarry as I dont't have a
// way of making resonite use them properly, but it will be necessary once that's solved.

use std::{
    error::Error,
    fmt::Display,
    io::{Read, Write},
    ops::Deref,
    path::{Path, PathBuf},
};

use config::{get_asset_store_path, get_item_store_path};
use smol::io::{AsyncRead, AsyncReadExt};

use crate::FileCorruptError::{BsonError, JsonError};

const BRSON_HEADER: [u8; 9] = [70u8, 114u8, 68u8, 84u8, 0u8, 0u8, 0u8, 0u8, 3u8];

#[derive(Debug, PartialEq)]
/// Main item asset of a package; a.k.a brson
pub struct ItemAsset {
    pub data: Vec<u8>,
    pub hash: String,
}

impl ItemAsset {
    pub fn get_path(&self) -> Option<PathBuf> {
        get_item_store_path().map(|p| {
            let mut name = self.hash.clone();
            if !name.ends_with(".brson") {
                name.push_str(".brson");
            }
            p.join(name)
        })
    }
}

#[derive(PartialEq)]
/// A supporting asset referenced by a package.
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
    pub save_time: std::time::SystemTime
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

impl Error for GetMainItemAssetError {}

impl From<bson::error::Error> for GetMainItemAssetError {
    fn from(value: bson::error::Error) -> Self {
        Self::InvalidBson(value)
    }
}

pub fn map_bson<F: FnMut(&mut bson::Bson)>(element: &mut bson::Bson, mut op: F) {
    map_bson_impl(element, &mut op);
}

pub fn map_doc<F: FnMut(&mut bson::Bson)>(element: &mut bson::Document, mut op: F) {
    map_doc_impl(element, &mut op);
}

fn map_bson_impl<F: FnMut(&mut bson::Bson)>(element: &mut bson::Bson, op: &mut F) {
    op(element);
    match element {
        bson::Bson::Document(doc) => map_doc_impl(doc, &mut *op),
        bson::Bson::Array(arr) => {
            for e in arr {
                map_bson_impl(e, &mut *op);
            }
        }
        _ => {}
    }
}

fn map_doc_impl<F: FnMut(&mut bson::Bson)>(element: &mut bson::Document, op: &mut F) {
    for (_, e) in element.iter_mut() {
        map_bson_impl(e, &mut *op);
    }
}

pub fn replace_string_from_bson(element: &mut bson::Bson, target: &str, with: &str) {
    map_bson(element, |e| {
        if let Some(s) = e.as_str() {
            *e = bson::Bson::String(s.replace(target, with));
        }
    });
}

pub fn replace_string_from_doc(element: &mut bson::Document, target: &str, with: &str) {
    for (_, e) in element.iter_mut() {
        replace_string_from_bson(e, target, with);
    }
}

pub const PACKDB: &str = "packdb://";

/// Replaces all instances of "packdb://"
pub fn replace_packdbs_from_doc(element: &mut bson::Document, with: &str) {
    replace_string_from_doc(element, PACKDB, with);
}
/// Replaces all instances of "packdb://"
pub fn replace_packdbs_from_bson(element: &mut bson::Bson, with: &str) {
    replace_string_from_bson(element, PACKDB, with);
}

impl Package {
    pub fn get_main_item_asset_bson(&self) -> Result<bson::Document, GetMainItemAssetError> {
        let asset = std::io::Cursor::new(self.item_asset.data.clone());
        let reader = read_bson_from_brson_bytes(asset)?;
        Ok(bson::Document::from_reader(reader)?)
    }
    pub fn get_main_item_asset_bson_with_url(
        &self,
        url: String,
    ) -> Result<bson::Document, GetMainItemAssetError> {
        let mut doc = self.get_main_item_asset_bson()?;
        replace_packdbs_from_doc(&mut doc, &url);
        Ok(doc)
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
impl Error for FileCorruptError {}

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

pub fn read_package_from_file(path: impl AsRef<Path>) -> Result<Package, PackageReadError> {
    let archive_bytes = std::fs::read(path.as_ref())?;
    read_package_from_bytes(archive_bytes.as_ref())
}

/// Writes a package in the Resonite package archive format.
pub fn write_package_to_file(
    package: &Package,
    path: impl AsRef<Path>,
) -> Result<(), std::io::Error> {
    let file = std::fs::File::create(path)?;
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let record = serde_json::json!({
        "id": "R-Main",
        "assetUri": format!("packdb:///{}", package.item_asset.hash),
        "name": package.name,
        "recordType": "object"
    });
    archive.start_file("R-Main.record", options)?;
    serde_json::to_writer(&mut archive, &record)
        .map_err(std::io::Error::other)?;
    archive.start_file(
        format!("Assets/{}", package.item_asset.hash),
        options,
    )?;
    archive.write_all(&package.item_asset.data)?;
    for asset in &package.assets {
        archive.start_file(format!("Assets/{}", asset.hash), options)?;
        archive.write_all(&asset.data)?;
    }
    archive.finish()?;
    Ok(())
}

/// Decodes brson bytes and returns a brotli decompressor over the payload.
pub fn read_bson_from_brson_bytes<R: Read>(
    mut bytes: R,
) -> Result<brotli::Decompressor<R>, GetMainItemAssetError> {
    let mut header = [0; 9];
    bytes
        .read_exact(&mut header)
        .map_err(|_| GetMainItemAssetError::ImproperlyCompressed)?;
    if header != BRSON_HEADER {
        return Err(GetMainItemAssetError::ImproperlyCompressed);
    }
    Ok(brotli::Decompressor::new(bytes, 1024))
}

pub struct Wrapper<R: AsyncRead + Unpin>(R);
impl<R: AsyncRead + Unpin> Read for Wrapper<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        smol::block_on(self.0.read(buf))
    }
}
/// Async version of `read_bson_from_brson_bytes`.
pub async fn async_read_bson_from_brson_bytes<R: AsyncRead + Unpin>(
    mut bytes: R,
) -> Result<brotli::Decompressor<Wrapper<R>>, GetMainItemAssetError> {
    let mut header = [0; 9];
    bytes
        .read_exact(&mut header)
        .await
        .map_err(|_| GetMainItemAssetError::ImproperlyCompressed)?;
    if header != BRSON_HEADER {
        return Err(GetMainItemAssetError::ImproperlyCompressed);
    }
    Ok(brotli::Decompressor::new(Wrapper(bytes), 1024))
}

/// Encodes a bson document into brson bytes
pub fn brson_from_bson<T: Write>(
    bson: impl Into<bson::Document>,
    into: &mut T,
) -> bson::error::Result<()> {
    let bson = bson.into();
    let buffer_size = 4096;
    let quality = 6; // Default balanced compression level (0 = fast, 11 = best)
    let lgwin = 22; // Sliding window size (22 is standard default)
    into.write_all(&BRSON_HEADER)?;
    let mut writer = brotli::CompressorWriter::new(into, buffer_size, quality, lgwin);
    bson.to_writer(&mut writer)?;
    writer.flush()?;
    Ok(())
}

/// Parses a .resonitepackage file
pub fn read_package_from_bytes(archive_bytes: &[u8]) -> Result<Package, PackageReadError> {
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
    let name = main_record
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or(PackageReadError::FileCorrupt(FileCorruptError::Other))?;
    let package = Package {
        name: name.to_string(),
        item_asset: ItemAsset {
            #[allow(clippy::unbuffered_bytes)]
            data: main_asset.bytes().collect::<Result<Vec<u8>, _>>()?,
            hash: main_asset_hash.into(),
        },
        assets,
        save_time: std::time::SystemTime::now()
    };
    package.get_main_item_asset_bson()?; // check if unmodified package has valid bson for main asset
    Ok(package)
}
