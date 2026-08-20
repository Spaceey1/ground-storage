use rusqlite_migration::{M, Migrations};

pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(
        r#"
            CREATE TABLE assets(id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE);
            
            
            CREATE TABLE folders(
              id INTEGER PRIMARY KEY,
              name TEXT NOT NULL,
              parent_folder_id INTEGER,
              FOREIGN KEY(parent_folder_id) REFERENCES folders(id) ON DELETE CASCADE
            );
            
            
            CREATE TABLE items(
              id INTEGER PRIMARY KEY,
              folder_id INTEGER,
              name TEXT NOT NULL,
              root TEXT NOT NULL,
              saved_at INTEGER NOT NULL,
              FOREIGN KEY(folder_id) REFERENCES folders(id)
            );
            
            
            CREATE TABLE asset_items(
              asset_id INTEGER NOT NULL,
              item_id INTEGER NOT NULL,
              PRIMARY KEY(asset_id, item_id),
              FOREIGN KEY(asset_id) REFERENCES assets(id) ON DELETE RESTRICT
              FOREIGN KEY(item_id) REFERENCES items(id) ON DELETE CASCADE
            );
            
            
            -- Useful indexes 
            CREATE INDEX idx_assets_hash ON assets(hash); 
            CREATE INDEX idx_folders_parent ON folders(parent_folder_id); 
            CREATE INDEX idx_items_folder ON items(folder_id); 
            CREATE INDEX idx_asset_items_item ON asset_items(item_id);
        "#,
    )])
}
