fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::configure()
        .compile_protos(&["proto/engine.proto"], &["proto"])?;
    println!("cargo:rerun-if-changed=proto/engine.proto");
    Ok(())
}
