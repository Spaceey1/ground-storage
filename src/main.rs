use config::get_asset_store_path;
use file_server::start_server;

fn main() {
    smol::block_on(async {
        let asset_path = get_asset_store_path().unwrap();
        start_server(asset_path).await;
    })
}
