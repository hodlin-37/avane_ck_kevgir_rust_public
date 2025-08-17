fn main() {
    #[cfg(windows)]
    {
        let _ = embed_resource::compile("icon.rc", std::iter::once(std::env::var("OUT_DIR").unwrap()));
    }
}