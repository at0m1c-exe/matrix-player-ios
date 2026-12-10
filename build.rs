fn main() {
    println!("cargo:rerun-if-changed=assets/app.res");
    // значок для самого exe-файла
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo:rustc-link-arg-bins={dir}/assets/app.res");
    }
}
