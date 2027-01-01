use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    if let Ok(sha) = env::var("GITHUB_SHA") {
        if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            println!("cargo:rustc-env=UT_SOURCE_REVISION={sha}");
        }
    }

    println!("cargo:rerun-if-changed=packaging/ut.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("packaging/ut.ico");
    let script = out.join("icon.rc");
    std::fs::write(
        &script,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    let res = out.join("icon.res");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = std::fs::read_dir(sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|dir| dir.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(script)
        .status()
        .expect("Windows SDK resource compiler required");
    assert!(status.success(), "Could not compile ut.ico");
    println!(
        "cargo:rustc-link-arg-bin=urbanthat-native={}",
        res.display()
    );
}
