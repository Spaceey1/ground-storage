use std::{error::Error, fmt::Display};

use crate::migrations::migrations;
use rusqlite::Connection;
mod migrations;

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

pub fn open_database(path: &str) -> Result<Connection, OpenDatabaseError> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrations().to_latest(&mut conn)?;
    Ok(conn)
}
