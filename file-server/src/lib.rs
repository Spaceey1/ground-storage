use std::path::Path;

/// Public facing server, serves only static assets
pub async fn start_server<T: networking::ConnectionGuard>(
    asset_folder: impl AsRef<Path>,
    conn: &T,
) {
    let mut app = tide::new();
    app.at("/").serve_dir(asset_folder).unwrap();
    app.listen(format!("0.0.0.0:{}", conn.get_port()))
        .await
        .unwrap();
}
