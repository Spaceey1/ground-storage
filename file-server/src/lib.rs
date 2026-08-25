use std::path::Path;

use trillium::Handler;
use trillium_logger::Logger;
use trillium_static::StaticFileHandler;

fn app(asset_folder: impl AsRef<Path>) -> impl Handler {
    (
        Logger::new(),
        StaticFileHandler::new(asset_folder)
    )
}

/// Public facing server, serves only static assets
pub async fn start_server<T: networking::ConnectionGuard>(
    asset_folder: impl AsRef<Path>,
    conn: &T,
) {
    trillium_smol::config()
        .with_host("0.0.0.0")
        .with_port(conn.get_port())
        .run_async(app(asset_folder))
        .await;
}
