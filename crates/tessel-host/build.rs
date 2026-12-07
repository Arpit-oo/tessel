//! The client is embedded into the binary (see `src/embed.rs`), so it must be built first.
use std::path::Path;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.join("index.html").is_file() {
        panic!("\n\nclient/dist missing — run `npm ci && npm run build` in client/\n\n");
    }
}
