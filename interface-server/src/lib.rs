use std::{error::Error, str::FromStr, sync::LazyLock};

use animx_builder::track_from_iter;
use database::{get_folder_by_id, open_database, read_folder};
use rusqlite::{Connection, types::FromSql};
use smol::lock::Mutex;
use tide::StatusCode::{self, InternalServerError};

static DB: LazyLock<Mutex<Connection>> = LazyLock::new(|| {
    Mutex::new(open_database(config::get_data_path().unwrap().join("data.db")).unwrap())
});

pub async fn start_server(port: u16) -> std::io::Result<()> {
    let addr = format!("127.0.0.1:{}", port);
    let mut app = tide::new();
    app.with(tide::log::LogMiddleware::new());
    app.at("/query/folderContent").get(get_folder);
    tide::log::start();
    app.listen(addr).await
}

struct Animation(animx_builder::Animation);

impl From<Animation> for tide::Response {
    fn from(val: Animation) -> Self {
        println!("t");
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

async fn get_folder(req: tide::Request<()>) -> tide::Result<Animation> {
    let mut db = DB.lock().await;
    let folder_id: i64 = read_single_param(req, "folderId")?;
    let folder = get_folder_by_id(&mut db, folder_id).ok();
    let folder_contents = to_internal(read_folder(&mut db, folder.as_ref()))?;
    let folder_ids = track_from_iter(
        folder_contents.folders.iter().map(|f| f.get_id() as i32),
        "folders".into(),
        "id".into(),
    );
    let folder_names = track_from_iter(
        folder_contents.folders.iter().map(|f| f.name.clone()),
        "folders".into(),
        "name".into(),
    );
    let item_ids = track_from_iter(
        folder_contents.items.iter().map(|f| f.get_id() as i32),
        "items".into(),
        "id".into(),
    );
    let item_names = track_from_iter(
        folder_contents.items.iter().map(|f| f.name.clone()),
        "items".into(),
        "name".into(),
    );
    let item_urls = track_from_iter(
        folder_contents
            .items
            .iter()
            .map(|f| format!("items/{}", f.main_asset_hash)),
        "items".into(),
        "url".into(),
    );
    Ok(animx_builder::Animation {
        tracks: vec![
            Box::new(folder_names),
            Box::new(folder_ids),
            Box::new(item_names),
            Box::new(item_ids),
            Box::new(item_urls),
        ],
    }
    .into())
}
