use std::path::Path;

use crate::upnp::add_port;

mod upnp;
/// Public facing server, serves only static assets
pub async fn start_server(asset_folder: impl AsRef<Path>) {
    let p = add_port(8000).unwrap();
    let mut app = tide::new();
    println!("{}", p.port);
    app.at("/assets").serve_dir(asset_folder).unwrap();
    app.listen(format!("0.0.0.0:{}", p.port)).await.unwrap();
}
