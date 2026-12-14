//! Incrusta icono, manifiesto y versión con `windres` (w64devkit).
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=W64DEVKIT");
    // El SDK de Corsair no se puede redistribuir: lo descarga `scripts/preparar.ps1`. Sin él,
    // Brisa compila igual, pero sin luces Corsair.
    println!("cargo:rustc-check-cfg=cfg(icue)");
    println!("cargo:rerun-if-changed=vendor/corsair");
    if std::path::Path::new("vendor/corsair/iCUESDK.x64_2019.dll").exists() {
        println!("cargo:rustc-cfg=icue");
    }
    let kit = env::var_os("W64DEVKIT").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\w64devkit")
    });
    let bin = kit.join("bin");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("recursos.o");
    let path = env::join_paths([bin.clone()].into_iter().chain(env::split_paths(&env::var_os("PATH").unwrap_or_default()))).unwrap();
    let r = Command::new(bin.join("windres.exe"))
        .current_dir("assets")
        .env("PATH", path)
        .args(["-i", "brisa.rc", "-O", "coff", "-o"])
        .arg(&out)
        .status();
    match r {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", out.display()),
        e => println!("cargo:warning=sin icono ni manifiesto: windres falló ({e:?})"),
    }
}
