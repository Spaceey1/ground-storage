use resonite_package::read_package_from_file;
use tempfile::tempdir;

use crate::*;
#[test]
fn can_connect() {
    let tdir = tempdir().unwrap();
    let path = tdir.path();
    open_database(path.join("test.db")).unwrap();
}
#[test]
fn can_save() {
    let tdir = tempdir().unwrap();
    println!("{:?}", tdir);
    let path = tdir.path();
    let mut db = open_database(path.join("test.db")).unwrap();
    let package = read_package_from_file("./src/tests/Box.resonitepackage").unwrap();
    save_package(&mut db, &package, None).unwrap();
    let saved = read_folder(&mut db, None).unwrap();
    assert_eq!(saved.items.len(), 1);
}
#[test]
fn folder_making() {
    let tdir = tempdir().unwrap();
    let path = tdir.path();
    let mut db = open_database(path.join("test.db")).unwrap();
    let folder = create_folder(&mut db, "test".into(), None).unwrap();
    let saved = read_folder(&mut db, None).unwrap();
    assert_eq!(saved.folders.len(), 1);
    let package = read_package_from_file("./src/tests/Box.resonitepackage").unwrap();
    save_package(&mut db, &package, Some(&folder)).unwrap();
    let saved = read_folder(&mut db, Some(&folder)).unwrap();
    assert_eq!(saved.items.len(), 1);
}
