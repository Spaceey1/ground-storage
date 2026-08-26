use std::sync::Arc;

use config::{get_asset_store_path, get_upload_watch_dir};
use networking::get_connection;

fn main() {
    smol::block_on(async {
        let connection = Arc::new(get_connection(8000).unwrap());
        let asset_path = get_asset_store_path().unwrap();
        let upload_path = get_upload_watch_dir().unwrap();
        println!(
            "External connection: {}:{}",
            connection.get_addr(),
            connection.get_port()
        );
        smol::spawn(file_watcher::start_file_watch(upload_path)).detach();
        let connection2 = connection.clone();
        smol::spawn(async move {
            let connection = connection2.clone();
            file_server::start_server(asset_path, connection.as_ref()).await;
        })
        .detach();
        smol::spawn(async move {
            let connection = connection;
            interface_server::start_server(connection.as_ref(), 7000).await
        })
        .await;
    })
}
