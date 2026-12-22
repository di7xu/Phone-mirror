use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let obj_path = out_dir.join("phone_mirror_res.o");

    let status = Command::new("windres")
        .args([
            "-i",
            "assets/app.rc",
            "-o",
            obj_path.to_str().expect("non-utf8 path"),
            "--input-format=rc",
            "--output-format=coff",
        ])
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        }
        Ok(s) => {
            println!("cargo:warning=windres exited with status {s}; icon not embedded");
        }
        Err(e) => {
            println!("cargo:warning=windres not available ({e}); icon not embedded");
        }
    }
}
