use std::{collections::HashMap, fmt::Debug, path::PathBuf, str::FromStr, sync::LazyLock};

use animx_builder::track_from_iter;
use config::get_item_store_path;
use database::{
    FolderContents, create_folder, get_asset_hashes_for_item, get_folder_by_id, get_item_by_id,
    get_items_by_search, open_database, read_folder,
};
use resonite_package::{brson_from_bson, read_bson_from_brson_bytes, replace_packdbs_from_doc};
use rusqlite::Connection;
use serde::Deserialize;
use smol::lock::Mutex;
use trillium::{Conn, Handler, conn_try, conn_unwrap};
use trillium_router::RouterConnExt;

pub static DB: LazyLock<Mutex<Connection>> = LazyLock::new(|| {
    Mutex::new(open_database(config::get_data_path().unwrap().join("data.db")).unwrap())
});

#[derive(Clone, Debug)]
struct State {
    public_addr: String,
}
// we take in a seperate port since this is a private facing api only. the external connection is
// needed only to check what url should be used for assets
pub fn start_server<T: networking::ConnectionGuard>(
    connection: &T,
    port: u16,
) -> impl Future<Output = ()> {
    trillium_smol::config()
        .with_host("127.0.0.1")
        .with_port(port)
        .with_shared_state(State {
            public_addr: format!("http://{}:{}", connection.get_addr(), connection.get_port()),
        })
        .run_async((
            trillium_logger::logger(),
            trillium_router::router()
                .get("/query/folderContent", get_folder)
                .get("/items/:name", get_item)
                .post("/addFolder", add_folder)
                .get("/query/search", search)
                .get("/exportItem", export_item)
                .get("/removeItem", delete_item)
                .post("/removeItem", delete_item),
        ))
}

struct Animation(animx_builder::Animation);

impl Handler for Animation {
    async fn run(&self, conn: Conn) -> Conn {
        let data = conn_try!(self.0.encode_animation("response"), conn);
        conn.with_response_header("content-type", "application/x-custom-format")
            .with_status(200)
            .with_body(data)
    }
}

impl From<animx_builder::Animation> for Animation {
    fn from(value: animx_builder::Animation) -> Self {
        Animation(value)
    }
}

impl From<FolderContents> for Animation {
    fn from(mut value: FolderContents) -> Self {
        value.items.sort_by_key(|prev| prev.save_time);
        let folder_ids = track_from_iter(
            value.folders.iter().map(|f| f.get_id() as i32),
            "folders".into(),
            "id".into(),
        );
        let folder_names = track_from_iter(
            value.folders.iter().map(|f| f.name.clone()),
            "folders".into(),
            "name".into(),
        );
        let item_ids = track_from_iter(
            value.items.iter().map(|f| f.get_id() as i32),
            "items".into(),
            "id".into(),
        );
        let item_names = track_from_iter(
            value.items.iter().map(|f| f.name.clone()),
            "items".into(),
            "name".into(),
        );
        let item_urls = track_from_iter(
            value
                .items
                .iter()
                .map(|f| format!("items/{}", f.main_asset_hash)),
            "items".into(),
            "url".into(),
        );
        animx_builder::Animation {
            tracks: vec![
                Box::new(folder_names),
                Box::new(folder_ids),
                Box::new(item_names),
                Box::new(item_ids),
                Box::new(item_urls),
            ],
        }
        .into()
    }
}

fn read_single_query_param<T: FromStr>(conn: &Conn, name: &str) -> Option<T> {
    serde_urlencoded::from_str::<HashMap<String, String>>(conn.querystring())
        .ok()
        .and_then(|mut v| v.remove(name).and_then(|v| v.parse::<T>().ok()))
}

/// Serves an item asset with `packdb://` references rewritten to the public url.
async fn get_item(conn: Conn) -> Conn {
    println!("a");
    static PATH: LazyLock<Option<PathBuf>> = LazyLock::new(get_item_store_path);
    let public_url = &conn_unwrap!(conn.shared_state::<State>(), conn).public_addr;
    println!("hash");
    let hash: &str = conn_unwrap!(conn.param("name"), conn);
    println!("{hash}");
    let p = conn_unwrap!(PATH.as_ref(), conn);
    let file = smol::fs::read(p.join(hash)).await;
    match file {
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound => conn.with_status(404),
            e => conn.with_status(500).with_body(e.to_string()),
        },
        Ok(file) => {
            let data = std::io::Cursor::new(file);
            let bson_data = conn_try!(read_bson_from_brson_bytes(data), conn);
            let mut bson = conn_try!(bson::Document::from_reader(bson_data), conn);
            replace_packdbs_from_doc(&mut bson, public_url);
            let mut out: Vec<u8> = Vec::new();
            conn_try!(brson_from_bson(bson, &mut out), conn);
            conn.ok(out)
        }
    }
}

async fn get_folder(conn: Conn) -> Conn {
    let mut db = DB.lock().await;
    let folder_id: i64 = read_single_query_param(&conn, "folderId").unwrap_or(-1);
    let folder = conn_try!(get_folder_by_id(&mut db, folder_id), conn);
    let folder_contents = conn_try!(read_folder(&mut db, folder.as_ref()), conn);
    let parent_id = folder.and_then(|f| f.get_parent_id());
    let parent_id_in_response = parent_id.unwrap_or(-1) as i32;
    let _parent_folder = track_from_iter(
        [parent_id_in_response].into_iter(),
        "folders".into(),
        "parentFolder".into(),
    );
    let mut anim = Animation::from(folder_contents);
    anim.0 = anim.0.add_track_from_iter(
        [parent_id_in_response].into_iter(),
        "folders".into(),
        "parentFolder".into(),
    );
    anim.run(conn).await
}

async fn add_folder(conn: Conn) -> Conn {
    #[derive(Deserialize, Debug)]
    struct AddFolderParam {
        #[serde(rename = "folderName")]
        folder_name: String,
        #[serde(rename = "folderId")]
        folder_id: i64,
    }
    let mut db = DB.lock().await;
    let Ok(params) = serde_urlencoded::from_str::<AddFolderParam>(conn.querystring()) else {
        return conn.with_status(400).with_body("Invalid request");
    };
    let folder = conn_try!(get_folder_by_id(&mut db, params.folder_id), conn);
    let new = conn_try!(
        create_folder(&mut db, params.folder_name, folder.as_ref()),
        conn
    );
    conn.ok(new.get_id().to_string())
}

async fn search(conn: Conn) -> Conn {
    let Some(user_query): Option<String> = read_single_query_param(&conn, "query") else {
        return conn.with_status(400).with_body("Invalid request");
    };
    let mut db = DB.lock().await;
    Animation::from(conn_try!(get_items_by_search(&mut db, &user_query), conn))
        .run(conn)
        .await
}

async fn delete_item(conn: Conn) -> Conn {
    let Some(item_id): Option<i64> = read_single_query_param(&conn, "itemId") else {
        return conn.with_status(400).with_body("Invalid request");
    };
    let mut db = DB.lock().await;
    let item = conn_unwrap!(conn_try!(get_item_by_id(&mut db, item_id), conn), conn);
    conn_try!(database::delete_item(&mut db, &item), conn);
    conn.ok("ok")
}

/// Exports the requested item as a `.resonitepackage` archive into the export directory.
async fn export_item(conn: Conn) -> Conn {
    let item_id: i64 = conn_unwrap!(read_single_query_param(&conn, "itemId"), conn);
    let (item, asset_hashes) = {
        let mut db = DB.lock().await;
        let item = conn_try!(get_item_by_id(&mut db, item_id), conn);
        let Some(item) = item else {
            return conn.with_status(404);
        };
        let asset_hashes = conn_try!(get_asset_hashes_for_item(&mut db, &item), conn);
        (item, asset_hashes)
    };
    let item_store = conn_unwrap!(get_item_store_path(), conn);
    let item_path = item_store.join(format!("{}.brson", item.main_asset_hash));
    let item_data = match smol::fs::read(&item_path).await {
        Ok(data) => data,
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound => return conn.with_status(404),
            e => {
                return conn.with_status(500).with_body(e.to_string());
            }
        },
    };
    let asset_store = conn_unwrap!(config::get_asset_store_path(), conn);
    let mut assets = Vec::new();
    for hash in asset_hashes {
        let data = match smol::fs::read(asset_store.join(&hash)).await {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return conn
                    .with_status(404)
                    .with_body(format!("asset {hash} not found"));
            }
            Err(e) => return conn.with_status(500).with_body(e.to_string()),
        };
        assets.push(resonite_package::Asset { data, hash });
    }
    let package = resonite_package::Package {
        name: item.name.clone(),
        item_asset: resonite_package::ItemAsset {
            data: item_data,
            hash: item.main_asset_hash.clone(),
        },
        assets,
        save_time: item.save_time,
    };
    let export_dir = conn_unwrap!(config::get_export_path(), conn);
    let output_file_path = export_dir.join(format!("{}.resonitepackage", item.name));
    if let Err(e) = resonite_package::write_package_to_file(&package, &output_file_path) {
        return conn.with_status(500).with_body(e.to_string());
    }
    conn.ok(output_file_path.to_string_lossy().to_string())
}
