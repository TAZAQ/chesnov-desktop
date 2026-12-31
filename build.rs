use std::{env, fs, path::Path};

fn main() {
    // Pack the module catalogue in the standalone executable. Paths inside
    // the executable are portable, even when building on Windows.
    println!("cargo:rerun-if-changed=assets/world");
    let mut entries = Vec::new();
    for dir in fs::read_dir("assets/world").unwrap() {
        let dir = dir.unwrap();
        if !dir.path().is_dir() {
            continue;
        }
        for file in fs::read_dir(dir.path()).unwrap() {
            let path = file.unwrap().path();
            if path
                .extension()
                .is_some_and(|s| s == "glb" || s == "jpg" || s == "png")
            {
                let key = path.strip_prefix("assets/world").unwrap();
                let key = key.to_str().unwrap().replace('\\', "/");
                entries.push(format!(r#"("{key}", || asset_bytes!("world/{key}"))"#));
            }
        }
    }
    entries.sort();
    let out = env::var_os("OUT_DIR").unwrap();
    fs::write(
        Path::new(&out).join("models.rs"),
        format!("&[{}]", entries.join(",\n")),
    )
    .unwrap();
}
