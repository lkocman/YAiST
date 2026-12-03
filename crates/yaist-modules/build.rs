//! Compiles the knowledge base in: every page of docs/knowledge-base (but
//! its README) becomes an `include_str!`, so YAiST answers from it offline,
//! however it is packaged. A new or changed page needs a rebuild.

use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/knowledge-base");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut pages: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "md") && p.file_name().is_some_and(|n| n != "README.md"))
        .collect();
    pages.sort();
    let mut out = String::from("/// The knowledge base's pages: (theme id, Markdown), by file name.\npub const PAGES: &[(&str, &str)] = &[\n");
    for p in &pages {
        println!("cargo:rerun-if-changed={}", p.display());
        let id = p.file_stem().and_then(|s| s.to_str()).expect("page names are UTF-8");
        let path = p.canonicalize().expect("page path");
        out.push_str(&format!("    ({id:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("knowledge_pages.rs");
    std::fs::write(dest, out).expect("write knowledge_pages.rs");
}
