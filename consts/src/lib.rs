macro_rules! PKG_NAME {
    () => {
        "ground-storage"
    };
}
#[cfg(test)]
pub const APPNAME: &str = concat!(PKG_NAME!(), "-test");
#[cfg(not(test))]
pub const APPNAME: &str = PKG_NAME!();
