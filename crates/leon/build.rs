//! Embed Leon's Windows icon in the executable.

fn main() -> Result<(), embed_resource::CompilationResult> {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    println!("cargo::rerun-if-changed=leon.rc");
    println!("cargo::rerun-if-changed=../../assets/leon.ico");
    embed_resource::compile("leon.rc", embed_resource::NONE).manifest_required()
}
