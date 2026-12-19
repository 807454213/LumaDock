mod resources;
fn main() {
    resources::embed(&std::path::PathBuf::from(
        std::env::var_os("OUT_DIR").unwrap(),
    ));
}
