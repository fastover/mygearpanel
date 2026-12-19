//! Embeds the Windows resources (the app icon) into `omnigear-app.exe`.
//!
//! Explorer, the taskbar and Alt+Tab show this icon, and the window loads
//! it from here (`ICON_RESOURCE_ID`). On other systems nothing happens.

#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    println!("cargo::rerun-if-changed=omnigear-app.rc");
    println!("cargo::rerun-if-changed=../../assets/icon/omnigear.ico");
    // Required, not optional: a Windows build without the icon is a bug
    // (e.g. no resource compiler), so it must fail instead of going unseen.
    match embed_resource::compile("omnigear-app.rc", embed_resource::NONE).manifest_required() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: cannot embed the app icon: {err}");
            ExitCode::FAILURE
        }
    }
}
