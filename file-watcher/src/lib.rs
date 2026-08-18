use std::{cell::RefCell, io::Read, path::Path};

use notify::{EventHandler, Watcher};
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
    loop {
        let file = smol::fs::read(path.as_ref()).await?;
        let file_size = file.len();
        let mut bytes = std::io::Cursor::new(file);
        // bytes 20 - 24 are the uncompressed size of the zip. https://en.wikipedia.org/wiki/ZIP_(file_format)
        bytes.set_position(20);
        let mut size_bytes: [u8; 4] = [0; 4];
        bytes.read_exact(&mut size_bytes)?;
        let target_size = u32::from_be_bytes(size_bytes);
        if target_size == file_size as u32 {
            return Ok(());
        } else {
            smol::Timer::after(std::time::Duration::from_secs(1)).await;
        };
    }
}
