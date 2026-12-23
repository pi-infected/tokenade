//! Windows: embed a VERSIONINFO resource in `tokenade.exe`.
//!
//! An executable with no version information (no product, company,
//! description or version in its Properties → Details tab) is one of the
//! features machine-learning antivirus engines weigh against a file; an
//! unsigned Rust binary without it was flagged `Trojan:Win32/Wacatac.B!ml`.
//! The resource names what the file is, so a person looking at it, or an
//! engine scoring it, sees Tokenade and its version.
//!
//! The resource is compiled with the target's `windres` (mingw-w64 on the
//! x86_64 runner, llvm-mingw for ARM64) and linked in as a COFF object.
//! Without a `windres` the build still succeeds with a warning, unless
//! `TOKENADE_REQUIRE_WINRES=1` (set by CI and the release workflow), where a
//! missing resource fails the build instead of shipping silently without it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../LICENSE-MIT");
    println!("cargo:rerun-if-env-changed=TOKENADE_REQUIRE_WINRES");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu")
    {
        return;
    }
    let required = env::var("TOKENADE_REQUIRE_WINRES").as_deref() == Ok("1");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc = out.join("tokenade.rc");
    let obj = out.join("tokenade-version.o");
    fs::write(&rc, version_rc()).expect("write tokenade.rc");

    for windres in windres_candidates() {
        let status = Command::new(&windres)
            .arg("--input")
            .arg(&rc)
            .arg("--output")
            .arg(&obj)
            .arg("--output-format=coff")
            .status();
        if status.is_ok_and(|s| s.success()) {
            println!("cargo:rustc-link-arg-bin=tokenade={}", obj.display());
            return;
        }
    }
    let msg = "no working windres: tokenade.exe is built without version information";
    if required {
        panic!("{msg} (TOKENADE_REQUIRE_WINRES=1)");
    }
    println!("cargo:warning={msg}");
}

/// `WINDRES` first, then the target-prefixed tool, the one next to the C
/// compiler cargo was given for this target, and a bare `windres`.
fn windres_candidates() -> Vec<PathBuf> {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let prefixed = format!("{arch}-w64-mingw32-windres");
    let target = env::var("TARGET").unwrap_or_default().replace('-', "_");
    let mut c: Vec<PathBuf> = env::var_os("WINDRES")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    c.push(PathBuf::from(&prefixed));
    if let Some(cc) = env::var_os(format!("CC_{target}")) {
        if let Some(dir) = Path::new(&cc).parent() {
            c.push(dir.join(&prefixed));
        }
    }
    c.push(PathBuf::from("windres"));
    c.push(PathBuf::from("llvm-windres"));
    c
}

fn version_rc() -> String {
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let mut n = version
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u16>().unwrap_or(0))
        .chain(std::iter::repeat(0));
    let (a, b, c) = (n.next().unwrap(), n.next().unwrap(), n.next().unwrap());
    // The copyright line of the licence, so the two never disagree.
    let copyright = fs::read_to_string("../../LICENSE-MIT")
        .ok()
        .and_then(|l| {
            l.lines()
                .find(|l| l.starts_with("Copyright"))
                .map(str::to_string)
        })
        .unwrap_or_default()
        .replace('"', "");
    // Numeric values instead of `#include <winver.h>`: a windres without the
    // Windows headers (a bare llvm-windres) still compiles it.
    // 0x40004 = VOS_NT_WINDOWS32, 0x1 = VFT_APP, 0x0 = VFT2_UNKNOWN.
    format!(
        r#"1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Tokenade"
      VALUE "FileDescription", "Tokenade - compacts tool output for AI coding agents"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "tokenade"
      VALUE "LegalCopyright", "{copyright}. MIT OR Apache-2.0"
      VALUE "OriginalFilename", "tokenade.exe"
      VALUE "ProductName", "Tokenade"
      VALUE "ProductVersion", "{version}"
      VALUE "Comments", "Open source: https://github.com/pi-infected/tokenade"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}
