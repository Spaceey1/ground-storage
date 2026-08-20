use std::{
    fmt::Display,
    ops::Deref,
    path::PathBuf,
    sync::{Arc, atomic::AtomicU32},
};

use clap::Parser;
use database::{create_folder, get_folders_by_name, open_database, save_package};
use event_listener::Event;
use futures::{future::join_all, lock::Mutex};
use indicatif::ProgressBar;
use resonite_package::{
    Asset, PACKDB, Package, brson_from_bson, map_doc, read_bson_from_brson_bytes,
    replace_string_from_doc,
};
use smol::{io::AsyncReadExt, stream::StreamExt};

#[derive(Parser, Clone, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(short, long)]
    asset_store: PathBuf,
    #[arg(short, long)]
    item_store: PathBuf,
    #[arg(short, long, default_value = PACKDB)]
    prefix: String,
}

static FILE_HANDLE_COUNT: AtomicU32 = AtomicU32::new(0);
const MAX_FILE_HANDLES: u32 = 512; // Default on linux is 1024, half of that to play it safe

fn increment_file_handle_count() {
    let mut task_count = FILE_HANDLE_COUNT.load(std::sync::atomic::Ordering::Acquire);
    loop {
        match FILE_HANDLE_COUNT.compare_exchange(
            task_count,
            task_count + 1,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        ) {
            Ok(_) => return,
            Err(actual) => task_count = actual,
        };
    }
}
fn decrement_file_handle_count(event: &Event) {
    let mut task_count = FILE_HANDLE_COUNT.load(std::sync::atomic::Ordering::Acquire);
    loop {
        match FILE_HANDLE_COUNT.compare_exchange(
            task_count,
            task_count - 1,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        ) {
            Ok(_) => {
                // notify other tasks that file handle spot has been freed
                event.notify(1);
                return;
            }
            Err(actual) => task_count = actual,
        };
    }
}
async fn wait_for_file_handle(event: &Event) {
    loop {
        let task_count = FILE_HANDLE_COUNT.load(std::sync::atomic::Ordering::Acquire);
        if task_count < MAX_FILE_HANDLES {
            increment_file_handle_count();
            break;
        }
        event.listen().await;
    }
}

fn set_env_if_not_present<T>(name: &str, value: T)
where
    T: Display,
{
    if std::env::var(name).is_err_and(|e| e == std::env::VarError::NotPresent) {
        unsafe { std::env::set_var(name, format!("{value}")) };
    } else {
        eprintln!("{name} is set, not overriding.");
    };
}

fn main() {
    set_env_if_not_present("SMOL_THREADS", 16);
    smol::block_on(async {
        let args = Args::parse();
        let item_files = smol::fs::read_dir(&args.item_store).await.unwrap();
        let should_replace = args.prefix != "packdb://";
        let event = Arc::new(Event::new());
        let db = Arc::new(Mutex::new(
            open_database(config::get_data_path().unwrap().join("data.db")).unwrap(),
        ));
        let item_count = smol::fs::read_dir(&args.item_store)
            .await
            .unwrap()
            .count()
            .await;
        let bar = Arc::new(ProgressBar::new(item_count as u64));
        let folder = {
            let mut db = db.lock().await;
            let folders = get_folders_by_name(&mut db, None, "Recovered").unwrap();
            folders
                .into_iter()
                .next()
                .unwrap_or_else(|| create_folder(&mut db, "Recovered".into(), None).unwrap())
        };
        let tasks = item_files
            .map(move |file| {
                let args = args.clone();
                let event = event.clone();
                let db = db.clone();
                let folder = folder.clone();
                let bar = bar.clone();
                smol::spawn(async move {
                    smol::spawn(async move {
                        let Ok(file) = file else {
                            return;
                        };
                        wait_for_file_handle(&event).await;
                        let mut file_handle = smol::fs::File::open(file.path()).await.unwrap();
                        let mut data = Vec::<u8>::new();
                        if file_handle.read_to_end(&mut data).await.is_err() {
                            decrement_file_handle_count(&event);
                            return;
                        };
                        let save_time = file_handle
                            .metadata()
                            .await
                            .map(|t| t.created().unwrap())
                            .unwrap_or(std::time::SystemTime::now());
                        drop(file_handle);
                        decrement_file_handle_count(&event);
                        let Ok(reader) = read_bson_from_brson_bytes(std::io::Cursor::new(&data))
                        else {
                            return;
                        };
                        let Ok(mut doc) = bson::Document::from_reader(reader) else {
                            return;
                        };
                        let file_name = file.file_name().to_string_lossy().deref().to_string();
                        let hash = file_name
                            .strip_suffix(".brson")
                            .unwrap_or(&file_name)
                            .to_string();
                        let mut assets = Vec::<Asset>::new();
                        if should_replace {
                            replace_string_from_doc(&mut doc, &args.prefix, "packdb://");
                        }
                        map_doc(&mut doc, |e| {
                            smol::block_on(async {
                                let Some(s) = e.as_str() else { return };
                                let prefix = format!("@{}/", args.prefix);
                                let Some(hash) = s.strip_prefix("@packdb:///") else {
                                    return;
                                };
                                wait_for_file_handle(&event).await;
                                let Ok(asset_data) =
                                    smol::fs::read(args.asset_store.join(hash)).await
                                else {
                                    decrement_file_handle_count(&event);
                                    return;
                                };
                                decrement_file_handle_count(&event);
                                assets.push(resonite_package::Asset {
                                    data: asset_data,
                                    hash: hash.to_string(),
                                });
                            })
                        });
                        let name = doc["Object"]["Name"]["Data"]
                            .as_str()
                            .unwrap_or("Recovered item")
                            .to_string();
                        let mut data = Vec::<u8>::new();
                        if brson_from_bson(doc, &mut data).is_err() {
                            return;
                        };
                        let item = Package {
                            name,
                            item_asset: resonite_package::ItemAsset { data, hash },
                            assets,
                            save_time,
                        };
                        {
                            let mut db = db.lock().await;
                            save_package(&mut db, &item, Some(&folder)).unwrap();
                        };
                    })
                    .await;
                    bar.inc(1);
                })
            })
            .collect::<Vec<_>>()
            .await;
        join_all(tasks).await;
        println!("✔️");
    });
}
