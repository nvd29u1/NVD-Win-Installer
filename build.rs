// Gan icon file exe tren Windows (nguon: assets/nvd_logo.ico do anh gui).
// Chi chay khi build cho Windows + co windres; neu thieu windres hoac loi thi
// chi canh bao va build tiep khong co icon, khong lam hong build.
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("assets").join("nvd_logo.ico");
    println!("cargo:rerun-if-changed=assets/nvd_logo.ico");
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") || !ico.is_file() {
        return;
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest_xml = out_dir.join("nvd_toolkit.manifest");
    let manifest_content = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
    if std::fs::write(&manifest_xml, manifest_content).is_err() {
        println!("cargo:warning=khong ghi duoc file manifest");
        return;
    }
    let rc_path = out_dir.join("nvd_logo.rc");
    let rc_content = format!(
        "1 ICON \"{}\"\n1 24 \"{}\"\n1 VERSIONINFO\nFILEVERSION 20,2,0,0\nPRODUCTVERSION 20,2,0,0\nFILEFLAGSMASK 0x3f\nFILEFLAGS 0\nFILEOS 0x40004\nFILETYPE 1\nFILESUBTYPE 0\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904b0\"\n    BEGIN\n      VALUE \"CompanyName\", \"NVD\\0\"\n      VALUE \"FileDescription\", \"NVD Toolkit - Cai Windows tu dong (by NVD)\\0\"\n      VALUE \"FileVersion\", \"20.2.0.0\\0\"\n      VALUE \"ProductName\", \"NVD Toolkit\\0\"\n      VALUE \"ProductVersion\", \"20.2.0.0\\0\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n",
        ico.to_string_lossy().replace('\\', "/"),
        manifest_xml.to_string_lossy().replace('\\', "/")
    );
    if std::fs::write(&rc_path, rc_content).is_err() {
        println!("cargo:warning=khong ghi duoc file .rc cho icon");
        return;
    }
    let obj_path = out_dir.join("nvd_logo.o");
    let windres = if target.starts_with("x86_64") {
        "x86_64-w64-mingw32-windres"
    } else {
        "i686-w64-mingw32-windres"
    };
    let status = Command::new(windres)
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .status();
    match status {
        Ok(s) if s.success() && obj_path.is_file() => {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
        _ => {
            println!("cargo:warning=khong chay duoc windres, exe se khong co icon rieng");
        }
    }
}
