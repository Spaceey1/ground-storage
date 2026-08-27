#[cfg(test)]
mod tests;

use resonite_package::{self, Package};
use std::{
    error::Error,
    fmt::Display,
    io::ErrorKind,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::migrations::migrations;
use rusqlite::{Connection, OptionalExtension, params};
mod migrations;

fn millis_to_system_time(millis: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis as u64)
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
/// A saved package and its metadata.
pub struct Item {
    id: i64,
    folder_id: Option<i64>,
    pub main_asset_hash: String,
    pub name: String,
    pub save_time: SystemTime,
}

impl Item {
    pub fn get_id(&self) -> i64 {
        self.id
    }
}

#[derive(Debug)]
pub enum OpenDatabaseError {
    QueryError(rusqlite::Error),
    MigrationError(rusqlite_migration::Error),
}

impl Display for OpenDatabaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::QueryError(e) => e.fmt(f),
            Self::MigrationError(e) => e.fmt(f),
        }
    }
}

impl Error for OpenDatabaseError {}

impl From<rusqlite::Error> for OpenDatabaseError {
    fn from(value: rusqlite::Error) -> Self {
        Self::QueryError(value)
    }
}

impl From<rusqlite_migration::Error> for OpenDatabaseError {
    fn from(value: rusqlite_migration::Error) -> Self {
        Self::MigrationError(value)
    }
}

/// Opens the database and runs pending migrations.
pub fn open_database<P>(path: P) -> Result<Connection, OpenDatabaseError>
where
    P: AsRef<Path>,
{
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrations().to_latest(&mut conn)?;
    Ok(conn)
}

#[derive(Debug)]
pub enum SavePackageError {
    DatabaseError(rusqlite::Error),
    FsError(std::io::Error),
    FolderDoesntExist,
}

impl Display for SavePackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FsError(e) => write!(f, "Error while writing item: {e}"),
            Self::FolderDoesntExist => write!(f, "Folder you're trying to save into doesn't exist"),
            Self::DatabaseError(e) => write!(f, "Error while interacting with the database: {e}"),
        }
    }
}

impl Error for SavePackageError {}

impl From<rusqlite::Error> for SavePackageError {
    fn from(value: rusqlite::Error) -> Self {
        SavePackageError::DatabaseError(value)
    }
}

impl From<std::io::Error> for SavePackageError {
    fn from(value: std::io::Error) -> Self {
        SavePackageError::FsError(value)
    }
}

pub fn save_package(
    conn: &mut Connection,
    package: &Package,
    folder: Option<&Folder>,
) -> Result<Item, SavePackageError> {
    let t = conn.transaction()?;
    let folder_id = folder.map(|folder| folder.id);
    t.execute(
        "INSERT INTO items (folder_id, name, root, saved_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            folder_id,
            package.name,
            package.item_asset.hash,
            package
                .save_time
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64
        ],
    )?;
    let main_hash = package.item_asset.hash.clone();
    let item_id = t.last_insert_rowid();
    for asset in package.assets.iter() {
        let id = t.query_one(
            "INSERT INTO assets (hash) VALUES (?1) ON CONFLICT(hash) DO UPDATE SET hash = excluded.hash RETURNING id",
            [asset.hash.clone()],
            |r|r.get::<_, u32>(0),
        )? ;
        t.execute(
            "INSERT INTO asset_items (asset_id, item_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![id, item_id],
        )?;
        let path = asset
            .get_path()
            .ok_or(SavePackageError::FsError(std::io::Error::other(
                "Error while getting storage path for assets",
            )))?;
        if let Err(e) = std::fs::write(path, &asset.data) {
            match e.kind() {
                ErrorKind::AlreadyExists => continue,
                _ => return Err(SavePackageError::FsError(e)),
            }
        }
    }
    let path = package
        .item_asset
        .get_path()
        .ok_or(SavePackageError::FsError(std::io::Error::other(
            "Error while getting storage path for items",
        )))?;
    std::fs::write(path, &package.item_asset.data)?;
    t.commit()?;
    Ok(Item {
        id: item_id,
        main_asset_hash: main_hash,
        name: package.name.clone(),
        folder_id,
        save_time: package.save_time,
    })
}

#[derive(Clone, Debug)]
pub struct Folder {
    id: i64,
    parent_id: Option<i64>,
    pub name: String,
}

impl Folder {
    pub fn get_id(&self) -> i64 {
        self.id
    }
    pub fn get_parent_id(&self) -> Option<i64> {
        self.parent_id
    }
}

pub fn create_folder(
    conn: &mut Connection,
    name: String,
    parent: Option<&Folder>,
) -> Result<Folder, rusqlite::Error> {
    let parent_id = parent.map(|p| p.id);
    conn.execute(
        "INSERT INTO folders (name, parent_folder_id) VALUES (?1, ?2)",
        params![name, parent_id],
    )?;
    let folder_id = conn.last_insert_rowid();
    Ok(Folder {
        id: folder_id,
        parent_id,
        name,
    })
}

#[derive(Clone, Debug)]
pub struct FolderContents {
    pub items: Vec<Item>,
    pub folders: Vec<Folder>,
}

pub fn read_folder(
    conn: &mut Connection,
    folder: Option<&Folder>,
) -> Result<FolderContents, rusqlite::Error> {
    let folder_id = folder.map(|folder| folder.id);
    let mut query = conn.prepare("SELECT id, name FROM folders WHERE parent_folder_id IS ?1")?;
    let folder_iter = query.query_map([folder_id], |row| {
        Ok(Folder {
            id: row.get(0)?,
            name: row.get(1)?,
            parent_id: folder_id,
        })
    })?;
    let folders = folder_iter.collect::<Result<Vec<Folder>, rusqlite::Error>>()?;

    let mut query =
        conn.prepare("SELECT id, name, root, saved_at FROM items where folder_id IS ?1")?;
    let item_iiter = query.query_map([folder_id], |row| {
        Ok(Item {
            id: row.get(0)?,
            name: row.get(1)?,
            main_asset_hash: row.get(2)?,
            save_time: millis_to_system_time(row.get(3)?),
            folder_id,
        })
    })?;
    let items = item_iiter.collect::<Result<Vec<Item>, rusqlite::Error>>()?;

    Ok(FolderContents { items, folders })
}

pub fn get_parent(
    conn: &mut Connection,
    folder: &Folder,
) -> Result<Option<Folder>, rusqlite::Error> {
    if let Some(id) = folder.parent_id {
        let found_folder =
            conn.query_one("SELECT name, parent_folder_id WHERE id IS ?1", [id], |f| {
                Ok(Folder {
                    id,
                    name: f.get(0)?,
                    parent_id: f.get(1)?,
                })
            })?;
        Ok(Some(found_folder))
    } else {
        Ok(None)
    }
}

pub fn get_folder_by_id(conn: &mut Connection, id: i64) -> Result<Option<Folder>, rusqlite::Error> {
    conn.query_one(
        "SELECT name, parent_folder_id FROM folders WHERE id IS ?1",
        [id],
        |f| {
            Ok(Folder {
                id,
                name: f.get(0)?,
                parent_id: f.get(1)?,
            })
        },
    )
    .optional()
}

pub fn get_folders_by_name(
    conn: &mut Connection,
    parent: Option<&Folder>,
    name: &str,
) -> Result<Vec<Folder>, rusqlite::Error> {
    let mut query = conn.prepare(
        "SELECT id, parent_folder_id FROM folders WHERE name == ?1 AND parent_folder_id IS ?2",
    )?;
    query
        .query_map(params![name, parent.map(|p| p.id)], |f| {
            Ok(Folder {
                id: f.get(0)?,
                parent_id: f.get(1)?,
                name: name.to_string(),
            })
        })?
        .collect()
}

pub fn get_items_by_search(
    conn: &mut Connection,
    user_query: &str,
) -> Result<FolderContents, rusqlite::Error> {
    let mut query =
        conn.prepare("SELECT id, name, root, folder_id, saved_at FROM items WHERE name LIKE ?1")?;
    let search_pattern = format!("%{user_query}%");
    let items: Result<Vec<Item>, rusqlite::Error> = query
        .query_map([search_pattern], |row| {
            Ok(Item {
                id: row.get(0)?,
                name: row.get(1)?,
                main_asset_hash: row.get(2)?,
                save_time: millis_to_system_time(row.get(3)?),
                folder_id: row.get(3)?,
            })
        })?
        .collect();
    Ok(FolderContents {
        items: items?,
        folders: Vec::new(),
    })
}

pub fn get_item_by_id(conn: &mut Connection, id: i64) -> Result<Option<Item>, rusqlite::Error> {
    conn.query_one(
        "SELECT name, folder_id, root, saved_at FROM items WHERE id IS ?1",
        [id],
        |f| {
            Ok(Item {
                id,
                name: f.get(0)?,
                folder_id: f.get(1)?,
                save_time: millis_to_system_time(f.get(3)?),
                main_asset_hash: f.get(2)?,
            })
        },
    )
    .optional()
}

pub fn get_asset_hashes_for_item(
    conn: &mut Connection,
    item: &Item,
) -> Result<Vec<String>, rusqlite::Error> {
    let mut query = conn.prepare(
        "SELECT assets.hash FROM assets
         INNER JOIN asset_items ON asset_items.asset_id = assets.id
         WHERE asset_items.item_id = ?1",
    )?;
    query
        .query_map([item.id], |row| row.get(0))?
        .collect()
}

/// Deletes `item` from the database and removes its stored file if it exists.
pub fn delete_item(conn: &mut Connection, item: &Item) -> Result<(), rusqlite::Error> {
    let t = conn.transaction()?;
    let rows = t.execute("DELETE FROM items WHERE id = ?1", [item.id])?;
    if rows == 1 {
        t.commit()?;
        if let Some(path) = config::get_item_store_path() {
            let path = path.join(&item.main_asset_hash);
            if let Err(e) = std::fs::remove_file(path) {
                eprintln!("{e}");
            };
        };
        Ok(())
    } else if rows == 0 {
        Err(rusqlite::Error::QueryReturnedNoRows)
    } else {
        Err(rusqlite::Error::QueryReturnedMoreThanOneRow)
    }
}
