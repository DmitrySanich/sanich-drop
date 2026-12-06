use std::path::PathBuf;
use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon = manifest.join("app.ico").to_string_lossy().replace('\\', "/");
    let rc_path = out.join("resource.rc");
    let obj_path = out.join("resource.o");

    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());
    let mut nums: Vec<u32> = ver
        .split('.')
        .map(|s| s.parse::<u32>().unwrap_or(0))
        .collect();
    while nums.len() < 4 {
        nums.push(0);
    }
    let ver_num = format!("{},{},{},{}", nums[0], nums[1], nums[2], nums[3]);
    let ver_str = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);

    let rc = format!(
        r#"#pragma code_page(65001)
1 VERSIONINFO
FILEVERSION {ver_num}
PRODUCTVERSION {ver_num}
FILEFLAGSMASK 0x3f
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
{{
BLOCK "StringFileInfo"
{{
BLOCK "040904b0"
{{
VALUE "CompanyName", "Diman Trans"
VALUE "LegalCopyright", "(c) 2026 Diman Trans"
VALUE "OriginalFilename", "SanichDrop.exe"
VALUE "FileVersion", "{ver_str}"
VALUE "ProductName", "Sanich Drop"
VALUE "ProductVersion", "{ver_str}"
VALUE "FileDescription", "Sanich Drop - application installer"
}}
}}
BLOCK "VarFileInfo"
{{
VALUE "Translation", 0x0409, 0x04b0
}}
}}
1 ICON "{icon}"
"#
    );
    std::fs::write(&rc_path, rc).expect("write resource.rc");

    // windres normally calls a C preprocessor; the resource has no includes,
    // so "cat" is enough and avoids requiring gcc in the Rust GNU toolchain.
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".to_string());
    let status = Command::new(windres)
        .arg("--preprocessor=cat")
        .arg("--input")
        .arg(&rc_path)
        .arg("--output")
        .arg(&obj_path)
        .arg("--output-format=coff")
        .status()
        .expect("failed to run windres");
    if !status.success() {
        panic!("windres failed with {status}");
    }
    println!("cargo:rerun-if-changed=app.ico");
    println!(
        "cargo:rustc-link-arg-bins={}",
        obj_path.to_string_lossy().replace('\\', "/")
    );
}
