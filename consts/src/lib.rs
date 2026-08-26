macro_rules! PKG_NAME {
    () => {
        "ground-storage"
    };
}
#[cfg(debug_assertions)]
pub const APPNAME: &str = concat!(PKG_NAME!(), "-test");
#[cfg(not(debug_assertions))]
pub const APPNAME: &str = PKG_NAME!();
