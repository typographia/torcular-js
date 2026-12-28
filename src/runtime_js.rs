//! JavaScript runtime prelude emitted before every generated action program.
//!
//! Keeping the Acrobat field/document model in one ECMAScript text keeps the
//! host-provided and built-in providers behaviourally identical while
//! `lib.rs` remains the Rust provider contract.

use std::io::Read;
use std::sync::OnceLock;

const RUNTIME_JS_BR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/runtime_js.br"));

pub(crate) fn runtime_js() -> &'static str {
    static RUNTIME_JS: OnceLock<String> = OnceLock::new();
    RUNTIME_JS
        .get_or_init(|| {
            let mut reader = brotli_decompressor::Decompressor::new(RUNTIME_JS_BR, 4096);
            let mut output = String::new();
            reader
                .read_to_string(&mut output)
                .expect("runtime JavaScript stream");
            output
        })
        .as_str()
}
