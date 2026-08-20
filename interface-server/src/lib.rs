use std::{error::Error, path::PathBuf, str::FromStr, sync::LazyLock};

use animx_builder::track_from_iter;
use config::get_item_store_path;
use database::{
    FolderContents, create_folder, get_folder_by_id, get_item_by_id, get_items_by_search,
    open_database, read_folder,
};
use resonite_package::{brson_from_bson, read_bson_from_brson_bytes, replace_packdbs_from_doc};
use rusqlite::Connection;
use serde::Deserialize;
use smol::lock::Mutex;
use tide::StatusCode::{self, InternalServerError, NotFound};

pub static DB: LazyLock<Mutex<Connection>> = LazyLock::new(|| {
    Mutex::new(open_database(config::get_data_path().unwrap().join("data.db")).unwrap())
});

#[derive(Clone, Debug)]
struct State {
    public_addr: String,
}
// we take in a seperate port since this is a private facing api only. the external connection is
// needed only to check what url should be used for assets
pub async fn start_server<T: networking::ConnectionGuard>(
    connection: &T,
    port: u16,
) -> std::io::Result<()> {
    let addr = format!("127.0.0.1:{}", port);
    let mut app = tide::with_state(State {
        public_addr: format!("http://{}:{}", connection.get_addr(), connection.get_port()),
    });
    app.with(tide::log::LogMiddleware::new());
    app.at("/query/folderContent").get(get_folder);
    app.at("items/:name").get(get_item);
    app.at("/addFolder").post(add_folder);
    app.at("/query/search").get(search);
    app.at("/removeItem").post(delete_item);
    tide::log::start();
    app.listen(addr).await
}

struct Animation(animx_builder::Animation);

impl From<Animation> for tide::Response {
    fn from(val: Animation) -> Self {
        let data = to_internal(val.0.encode_animation("response")).unwrap();
        let mut r = tide::Response::new(StatusCode::Ok);
        r.set_body(data);
        r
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

fn to_internal<E: Error + Send + Sync + 'static, T>(result: Result<T, E>) -> tide::Result<T> {
    result.map_err(|e| {
        eprintln!("{e}");
        tide::Error::new(InternalServerError, e)
    })
}

fn read_single_param<T: FromStr, R>(req: tide::Request<R>, name: &str) -> Result<T, tide::Error> {
    let (_, folder_id) =
        req.url()
            .query_pairs()
            .find(|(k, _)| k == name)
            .ok_or(tide::Error::from_str(
                tide::StatusCode::BadRequest,
                format!("{} not set", name),
            ))?;
    folder_id.parse::<T>().map_err(|_| {
        tide::Error::from_str(
            StatusCode::BadRequest,
            format!("{} was not valid type", name),
        )
    })
}

async fn get_item(req: tide::Request<State>) -> tide::Result<tide::Body> {
    static PATH: LazyLock<Option<PathBuf>> = LazyLock::new(get_item_store_path);
    let hash = req.param("name")?;
    let p = PATH.as_ref().ok_or(tide::Error::from_str(
        InternalServerError,
        "Error while getting item store path, you will not be able to spawn items",
    ))?;
    let file = smol::fs::read(p.join(hash)).await;
    match file {
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound => {
                Err(tide::Error::from_str(NotFound, "Item doesn't exist"))
            }
            e => Err(tide::Error::from_str(
                InternalServerError,
                format!("Error while reading item: {e}"),
            )),
        },
        Ok(file) => {
            let data = std::io::Cursor::new(file);
            let bson_data = read_bson_from_brson_bytes(data)?;
            let mut bson = bson::Document::from_reader(bson_data)?;
            replace_packdbs_from_doc(&mut bson, &req.state().public_addr);
            let mut out: Vec<u8> = Vec::new();
            brson_from_bson(bson, &mut out)?;
            let response = tide::Body::from_bytes(out);
            Ok(response)
        }
    }
}

async fn get_folder(req: tide::Request<State>) -> tide::Result<Animation> {
    let mut db = DB.lock().await;
    let folder_id: i64 = read_single_param(req, "folderId")?;
    let folder = get_folder_by_id(&mut db, folder_id)?;
    let folder_contents = to_internal(read_folder(&mut db, folder.as_ref()))?;
    let parent_id = if let Some(folder) = folder {
        folder.get_parent_id().map(|id| id as i32).unwrap_or(0)
    } else {
        -1
    };
    let _parent_folder = track_from_iter(
        [parent_id].into_iter(),
        "folders".into(),
        "parentFolder".into(),
    );
    let mut anim = Animation::from(folder_contents);
    anim.0 = anim.0.add_track_from_iter(
        [parent_id].into_iter(),
        "folders".into(),
        "parentFolder".into(),
    );
    Ok(anim)
}

async fn add_folder(req: tide::Request<State>) -> tide::Result<String> {
    #[derive(Deserialize, Debug)]
    struct AddFolderParam {
        #[serde(rename = "folderName")]
        folder_name: String,
        #[serde(rename = "folderId")]
        folder_id: i64,
    }
    let mut db = DB.lock().await;
    let params = req.query::<AddFolderParam>()?;
    let folder = get_folder_by_id(&mut db, params.folder_id)?;
    let new = create_folder(&mut db, params.folder_name, folder.as_ref())?;
    Ok(new.get_id().to_string())
}

async fn search(req: tide::Request<State>) -> tide::Result<Animation> {
    let user_query: String = read_single_param(req, "query")?;
    let mut db = DB.lock().await;
    Ok(get_items_by_search(&mut db, &user_query)?.into())
}

async fn delete_item(req: tide::Request<State>) -> tide::Result<String> {
    let item_id: i64 = read_single_param(req, "itemId")?;
    let mut db = DB.lock().await;
    let item = get_item_by_id(&mut db, item_id)?.ok_or(tide::Error::from_str(
        tide::StatusCode::NotFound,
        "Item with specified id not found.",
    ))?;
    database::delete_item(&mut db, &item)?;
    Ok("ok".into())
}
