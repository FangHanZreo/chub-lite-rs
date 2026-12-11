use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    let kits = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .map(|path| path.join("Windows Kits").join("10").join("bin"))?;
    let mut versions = fs::read_dir(&kits)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    versions.sort();
    versions.reverse();
    for version in versions {
        let candidate = version.join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc = find_rc().unwrap_or_else(|| PathBuf::from("rc.exe"));
    let resource = out.join("chub-lite.res");
    let status = Command::new(&rc)
        .current_dir(&manifest)
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg("app.rc")
        .status()
        .unwrap_or_else(|error| panic!("无法运行 rc.exe ({}): {error}", rc.display()));
    assert!(status.success(), "rc.exe 编译图标资源失败");
    println!("cargo:rustc-link-arg={}", resource.display());
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/chub-lite.ico");
    println!("cargo:rerun-if-changed=build.rs");
}
