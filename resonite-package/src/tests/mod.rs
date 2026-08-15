use smol::lock::RwLock;

use crate::{Asset, ItemAsset, Package, read_bson_from_brson_bytes, read_package_from_bytes};
#[test]
fn known_package_parses() {
    let record_data = include_bytes!("./item_rec");
    let main = ItemAsset {
        hash: "2466fe2ab57fe27dea26436daedcfd474f3a67226ce47fc2cb7ec51d6338b61a".into(),
        data: record_data.into(),
    };
    assert_eq!(
        {
            let bytes = include_bytes!("./Box.resonitepackage");
            println!("{}", bytes.len());
            read_package_from_bytes(bytes, "test".to_string()).expect("when unpacking")
        },
        Package {
            name: "test".to_string(),
            item_asset: main,
            assets: Vec::new()
        }
    );
}
#[test]
fn known_item_asset_parses() {
    let record_data = include_bytes!("./item_rec");
    let reader = read_bson_from_brson_bytes(std::io::Cursor::new(record_data)).unwrap();
    bson::Document::from_reader(reader).unwrap();
}
