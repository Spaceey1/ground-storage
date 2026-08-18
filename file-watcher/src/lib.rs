use fs2::FileExt;
use notify::{EventHandler, Watcher};
use std::path::Path;
struct ChannelWrapper(smol::channel::Sender<notify::Result<notify::Event>>);
impl EventHandler for ChannelWrapper {
    fn handle_event(&mut self, event: notify::Result<notify::Event>) {
        self.0.try_send(event).unwrap();
    }
}

pub async fn start_file_watch(dir: impl AsRef<Path>) -> notify::Result<()> {
    let (tx, rx) = smol::channel::unbounded::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(ChannelWrapper(tx))?;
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
                if event.kind == notify::EventKind::Create(notify::event::CreateKind::File) {
                    for path in event.paths {
                        wait_for_zip_write(&path).await.unwrap();
                        match resonite_package::read_package_from_file(&path) {
                            Ok(package) => {
                                let mut conn = interface_server::DB.lock().await;
                                match database::save_package(&mut conn, &package, None) {
                                    Ok(_) => {
                                        if let Err(e) = smol::fs::remove_file(path).await {
                                            eprintln!("Couldn't remove file: {e}")
                                        };
                                    }
                                    Err(e) => eprintln!("{e}"),
                                }
                            }
                            Err(e) => eprintln!("{e}"),
                        }
                    }
                }
            }
        }
    }
}

pub async fn wait_for_zip_write(path: impl AsRef<Path>) -> std::io::Result<()> {
    let file = std::fs::File::open(&path).unwrap();
    println!("Waiting for lock on {}", path.as_ref().to_string_lossy());
    smol::unblock(move || file.lock_exclusive()).await?;
    println!("Done waiting");
    Ok(())
}
