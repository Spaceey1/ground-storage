use config::get_asset_store_path;

fn main() {
    smol::block_on(async {
        let asset_path = get_asset_store_path().unwrap();
        smol::spawn(file_server::start_server(asset_path)).detach();
        smol::spawn(interface_server::start_server(7000))
            .await
            .unwrap();
    })
}
