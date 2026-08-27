use async_tungstenite::accept_async;
use database::get_folder_by_id;
use fs2::FileExt;
use notify::{EventHandler, Watcher};
use smol::stream::StreamExt;
use std::{path::Path, sync::atomic::AtomicI64};
struct ChannelWrapper(smol::channel::Sender<notify::Result<notify::Event>>);
impl EventHandler for ChannelWrapper {
    fn handle_event(&mut self, event: notify::Result<notify::Event>) {
        self.0.try_send(event).unwrap();
    }
}

static FOCUSED_FOLDER_ID: AtomicI64 = AtomicI64::new(-1);

fn get_focused_id() -> i64 {
    FOCUSED_FOLDER_ID.load(std::sync::atomic::Ordering::Relaxed)
}

/// Watches `dir` and saves new package files into the currently focused folder.
pub async fn start_file_watch(dir: impl AsRef<Path>) -> notify::Result<()> {
    let (tx, rx) = smol::channel::unbounded::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(ChannelWrapper(tx))?;
    smol::spawn(start_websocket()).detach();
    watcher.watch(dir.as_ref(), notify::RecursiveMode::NonRecursive)?;
    loop {
        let Ok(event) = rx.recv().await else {
            continue;
        };
        match event {
            Err(e) => {
                eprintln!("Watch dir error: {e}")
            }
            Ok(event) => {
                if event.kind != notify::EventKind::Create(notify::event::CreateKind::File) {
                    continue;
                }
                for path in event.paths {
                    let mut conn = interface_server::DB.lock().await;
                    let id = get_focused_id();
                    let folder = match get_folder_by_id(&mut conn, id) {
                        Ok(Some(folder)) => folder,
                        Ok(None) => {
                            eprintln!("Folder {id} doesn't exist");
                            continue;
                        }
                        Err(e) => {
                            eprintln!("Failed to get folder {id}: {e}");
                            continue;
                        }
                    };
                    if let Err(e) = wait_for_zip_write(&path).await {
                        eprintln!("Failed waiting for zip file {:?}: {e}", path);
                        continue;
                    }
                    let package = match resonite_package::read_package_from_file(&path) {
                        Ok(package) => package,
                        Err(e) => {
                            eprintln!("Failed to read package {:?}: {e}", path);
                            continue;
                        }
                    };
                    if let Err(e) = database::save_package(&mut conn, &package, Some(&folder)) {
                        eprintln!("Failed to save package {:?} to folder {id}: {e}", path);
                        continue;
                    }
                    if let Err(e) = smol::fs::remove_file(&path).await {
                        eprintln!(
                            "Package {:?} was saved, but couldn't remove the file: {e}",
                            path
                        );
                    }
                }
            }
        }
    }
}

/// Runs a local websocket server that selects which folder new uploads land in.
pub async fn start_websocket() -> std::io::Result<()> {
    let socket = smol::net::TcpListener::bind("127.0.0.1:8765").await?; // TODO: make configurable
    while let Ok((stream, _)) = socket.accept().await {
        let mut ws_stream = accept_async(stream).await.map_err(std::io::Error::other)?;
        while let Some(Ok(msg)) = ws_stream.next().await {
            let Ok(msg) = msg.to_text() else {
                eprintln!("Websocket message invalid");
                continue;
            };
            let Ok(id) = msg.parse::<i64>() else {
                eprintln!("{msg} is not a valid int");
                continue;
            };
            println!("Changing focused id to {id}");
            FOCUSED_FOLDER_ID.store(id, std::sync::atomic::Ordering::Relaxed);
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::BrokenPipe,
        "websocket stream stopped listening",
    ))
}

/// Waits for the exclusive file lock to clear, which means the file finished being written.
pub async fn wait_for_zip_write(path: impl AsRef<Path>) -> std::io::Result<()> {
    let file = std::fs::File::open(&path).unwrap();
    println!("Waiting for lock on {}", path.as_ref().to_string_lossy());
    smol::unblock(move || file.lock_exclusive()).await?;
    println!("Done waiting");
    Ok(())
}
