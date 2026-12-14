fn main() {
    let dir = std::env::var("MPV_LIB_DIR").unwrap_or("/opt/homebrew/opt/mpv/lib".into());
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=dylib=mpv");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
}
