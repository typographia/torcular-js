use std::env;
use std::fs;
use std::io::Write;
use std::path::Path;

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
    let out_dir = env::var("OUT_DIR").expect("out dir");
    let source = Path::new(&manifest).join("src/runtime.js");
    println!("cargo:rerun-if-changed={}", source.display());
    let raw = fs::read(&source).expect("read runtime.js");
    let quality = if env::var("PROFILE").as_deref() == Ok("release") {
        11
    } else {
        9
    };
    let mut compressed = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut compressed, 4096, quality, 22);
        writer.write_all(&raw).expect("compress runtime.js");
    }
    let target = Path::new(&out_dir).join("runtime_js.br");
    fs::write(target, compressed).expect("write compressed runtime.js");
}
