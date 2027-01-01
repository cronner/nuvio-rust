//! Nuvio TV (Android TV) preview-bin til Windows.
//!
//! Den samme TV-UI kører på Android gennem `android_main` i `tv.rs`.
//! Start med `--demo` (eller miljøvariablen `NUVIO_TV_DEMO=1`) for at se
//! hele appen med eksempeldata uden login og uden server.

fn main() {
    let demo = std::env::args().any(|arg| arg == "--demo")
        || std::env::var("NUVIO_TV_DEMO")
            .is_ok_and(|value| !value.is_empty() && value != "0");
    nuvio_desktop_lib::tv::run_preview(demo);
}
