use flate2::{Compression, write::GzEncoder};
use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=NUVIO_EMBED_LIBMPV_PATH");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let generated_rs = out_dir.join("embedded_libmpv.rs");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    // Brug NUVIO_EMBED_LIBMPV_PATH hvis den er sat. Ellers brug libs/libmpv-2.dll i projektroden.
    let explicit = env::var("NUVIO_EMBED_LIBMPV_PATH")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let default_dll = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("../../libs/libmpv-2.dll");
    let dll_path = match explicit {
        Some(path) => Some(PathBuf::from(path)),
        None => default_dll.exists().then_some(default_dll),
    };
    if let Some(ref path) = dll_path {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    let mut embedded = false;
    if target_os == "windows" {
        if let Some(src_path) = dll_path {
            let raw = fs::read(&src_path).unwrap_or_else(|e| {
                panic!("Failed to read libmpv dll ({}): {e}", src_path.display())
            });
            let gz_path = out_dir.join("libmpv-2.dll.gz");
            let gz_file = File::create(&gz_path).expect("create libmpv-2.dll.gz");
            let mut encoder = GzEncoder::new(gz_file, Compression::default());
            encoder.write_all(&raw).expect("compress libmpv-2.dll");
            encoder.finish().expect("finish gzip libmpv-2.dll");
            embedded = true;
        } else {
            println!(
                "cargo:warning=libmpv-2.dll blev ikke fundet i libs/. Exe-filen faar ingen indlejret afspiller."
            );
        }
    }

    let content = if embedded {
        "#[allow(dead_code)]\npub static EMBEDDED_LIBMPV_GZ: Option<&[u8]> = Some(include_bytes!(concat!(env!(\"OUT_DIR\"), \"/libmpv-2.dll.gz\")));\n"
    } else {
        "#[allow(dead_code)]\npub static EMBEDDED_LIBMPV_GZ: Option<&[u8]> = None;\n"
    };
    fs::write(&generated_rs, content).expect("write embedded_libmpv.rs");

    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui-native/app.slint", config)
        .expect("Failed to compile Slint UI");

    // Nuvio TV (Android TV) har sin egen Slint-UI. Den kompileres til sin egen
    // fil, så desktop-vinduet og TV-vinduet beholder hver sine typer.
    let tv_input = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"))
        .join("ui-tv")
        .join("app.slint");
    let tv_output = out_dir.join("tv_ui.rs");
    let tv_inputs = slint_build::compile_with_output_path(
        &tv_input,
        &tv_output,
        slint_build::CompilerConfiguration::new().with_style("fluent-dark".into()),
    )
    .expect("Failed to compile TV Slint UI");
    for path in tv_inputs {
        println!("cargo:rerun-if-changed={}", path.display());
    }

    if target_os == "windows" && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        embed_windows_icon(&out_dir);
    }
}

/// Embeds icons/icon.ico into the exe, so Explorer and the taskbar show the
/// Nuvio icon. Uses rc.exe from the Windows SDK (or the RC_EXE env var).
fn embed_windows_icon(out_dir: &std::path::Path) {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico = manifest_dir.join("icons").join("icon.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    if !ico.exists() {
        println!("cargo:warning=icons/icon.ico mangler; exe-filen faar standardikon");
        return;
    }
    let Some(rc) = find_rc_exe() else {
        println!("cargo:warning=rc.exe blev ikke fundet; exe-filen faar standardikon");
        return;
    };
    let rc_file = out_dir.join("app_icon.rc");
    let res_file = out_dir.join("app_icon.res");
    // rc.exe treats backslashes in quoted paths as escapes, so use forward slashes.
    let ico_path = ico.display().to_string().replace('\\', "/");
    fs::write(&rc_file, format!("1 ICON \"{ico_path}\"\n")).expect("write app_icon.rc");
    let status = std::process::Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", res_file.display()),
        _ => println!("cargo:warning=rc.exe kunne ikke kompilere app-ikonet"),
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(p) = env::var("RC_EXE") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    // Windows SDK: <Program Files (x86)>\Windows Kits\10\bin\<version>\x64\rc.exe
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Ok(pf) = env::var(var) else { continue };
        let root = PathBuf::from(pf).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(&root) else { continue };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for v in versions.iter().rev() {
            let cand = v.join("x64").join("rc.exe");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    if let Ok(paths) = env::var("PATH") {
        for dir in env::split_paths(&paths) {
            let cand = dir.join("rc.exe");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}
