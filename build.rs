//! Build script: embed the application icon into the Windows executable so it
//! shows in Explorer, the taskbar, Windows search, and on shortcuts, instead of
//! the default program icon.

fn main() {
    #[cfg(windows)]
    embed_icon();
}

#[cfg(windows)]
fn embed_icon() {
    println!("cargo:rerun-if-changed=assets/cindershift.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/cindershift.ico");
    // Version info so Task Manager, Explorer's Properties, and the process list
    // show a friendly "Cindershift" name and description rather than the raw
    // executable name.
    res.set("FileDescription", "Cindershift");
    res.set("ProductName", "Cindershift");
    res.set("OriginalFilename", "cindershift.exe");
    res.set("CompanyName", "Cindershift");
    res.set("LegalCopyright", "MIT License");

    // winresource sometimes fails to auto-locate the Windows SDK's rc.exe when
    // the registry-recorded SDK version doesn't match the installed bin folder.
    // Find the newest rc.exe ourselves and hand winresource its directory.
    if let Some(dir) = find_rc_dir() {
        res.set_toolkit_path(&dir);
    }

    if let Err(e) = res.compile() {
        // Don't fail the whole build if the resource compiler is missing; the
        // app still runs, just without an embedded icon.
        println!("cargo:warning=could not embed icon: {e}");
    }
}

/// Locate the directory holding the newest `rc.exe` in the Windows 10/11 SDK.
#[cfg(windows)]
fn find_rc_dir() -> Option<String> {
    let roots = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ];
    let mut best: Option<(String, String)> = None; // (version, dir)
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let version = entry.file_name().to_string_lossy().into_owned();
            let dir = entry.path().join("x64");
            if dir.join("rc.exe").is_file() {
                let dir = dir.to_string_lossy().into_owned();
                match &best {
                    Some((v, _)) if *v >= version => {}
                    _ => best = Some((version, dir)),
                }
            }
        }
    }
    best.map(|(_, dir)| dir)
}
