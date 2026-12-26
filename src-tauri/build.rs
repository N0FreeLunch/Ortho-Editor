use std::fs;
use std::path::{Path, PathBuf};

fn stage_frontend_asset(manifest_dir: &Path, rel_src: &str, rel_dst: &str) {
    let src: PathBuf = manifest_dir.join(rel_src);
    let dst: PathBuf = manifest_dir.join(rel_dst);

    println!("cargo:rerun-if-changed={}", src.display());

    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|err| {
            panic!("Failed to create dist directory `{}`: {err}", parent.display());
        });
    }

    fs::copy(&src, &dst).unwrap_or_else(|err| {
        panic!(
            "Failed to stage frontend asset `{}` -> `{}`: {err}",
            src.display(),
            dst.display()
        );
    });
}

fn find_item_vectors_dir(manifest_dir: &Path) -> Option<PathBuf> {
    if let Some(data_path) = std::env::var_os("D2R_DATA_PATH") {
        let candidate = PathBuf::from(data_path).join("assets/item-vectors");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }

    for rel in ["../d2r-data/assets/item-vectors", "../../d2r-data/assets/item-vectors"] {
        let candidate = manifest_dir.join(rel);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }

    None
}

fn needs_copy(src: &Path, dst: &Path) -> bool {
    let Ok(src_meta) = fs::metadata(src) else {
        return true;
    };
    let Ok(dst_meta) = fs::metadata(dst) else {
        return true;
    };
    if src_meta.len() != dst_meta.len() {
        return true;
    }
    match (src_meta.modified(), dst_meta.modified()) {
        (Ok(src_time), Ok(dst_time)) => src_time > dst_time,
        _ => true,
    }
}

fn sync_vector_dir(src_dir: &Path, dst_dir: &Path) {
    fs::create_dir_all(dst_dir).unwrap_or_else(|err| {
        panic!(
            "Failed to create vector dist directory `{}`: {err}",
            dst_dir.display()
        );
    });

    let entries = fs::read_dir(src_dir).unwrap_or_else(|err| {
        panic!("Failed to read vector directory `{}`: {err}", src_dir.display());
    });

    for entry in entries {
        let entry = entry.unwrap_or_else(|err| {
            panic!("Failed to read entry in `{}`: {err}", src_dir.display());
        });
        let src_path = entry.path();
        let file_name = entry.file_name();
        if file_name == "catalog.json" {
            continue;
        }
        let dst_path = dst_dir.join(&file_name);

        if src_path.is_dir() {
            sync_vector_dir(&src_path, &dst_path);
        } else if src_path.is_file() {
            if needs_copy(&src_path, &dst_path) {
                fs::copy(&src_path, &dst_path).unwrap_or_else(|err| {
                    panic!(
                        "Failed to stage vector asset `{}` -> `{}`: {err}",
                        src_path.display(),
                        dst_path.display()
                    );
                });
            }
        }
    }
}

fn stage_item_vectors(manifest_dir: &Path) {
    println!("cargo:rerun-if-env-changed=D2R_DATA_PATH");

    let Some(src_dir) = find_item_vectors_dir(manifest_dir) else {
        println!(
            "cargo:warning=d2r-data/assets/item-vectors not found; SVG item icons will not be bundled in dist/item-vectors"
        );
        return;
    };

    println!("cargo:rerun-if-changed={}", src_dir.display());
    let dst_dir = manifest_dir.join("dist/item-vectors");
    sync_vector_dir(&src_dir, &dst_dir);
}

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );

    stage_frontend_asset(&manifest_dir, "../frontend/index.html", "dist/index.html");
    stage_frontend_asset(&manifest_dir, "../frontend/styles.css", "dist/styles.css");
    stage_frontend_asset(
        &manifest_dir,
        "../frontend/build/main.js",
        "dist/build/main.js",
    );
    stage_item_vectors(&manifest_dir);

    tauri_build::build();
}
