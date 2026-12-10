//! Finds `libcef.so` at run time in development: an rpath to `CEF_PATH`. Packaging sets
//! `$ORIGIN` instead (step 8).
fn main() {
    println!("cargo:rerun-if-env-changed=CEF_PATH");
    if let Ok(dir) = std::env::var("CEF_PATH")
        && !dir.is_empty()
    {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    }
}
