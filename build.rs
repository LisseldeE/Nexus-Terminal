fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("icon.ico");
    res.set("ProductName", "Nexus Terminal");
    res.set("FileDescription", "Nexus Terminal");
    res.set("CompanyName", "Lisselde_E");
    res.set("LegalCopyright", "Copyright (c) 2026 Lisselde_E");
    res.set("OriginalFilename", "nt.exe");
    res.set("InternalName", "nt");
    res.set("Comments", "Author: Lisselde_E");

    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let display_version = if version.matches('.').count() == 2 {
        format!("{version}.0")
    } else {
        version
    };
    res.set("FileVersion", &display_version);
    res.set("ProductVersion", &display_version);

    let mut parts = display_version
        .split('.')
        .filter_map(|part| part.parse::<u64>().ok());
    let mut packed_version = 0u64;
    for index in 0..4 {
        let part = parts.next().unwrap_or(0) & 0xFFFF;
        packed_version |= part << (48 - 16 * index);
    }
    res.set_version_info(
        winresource::VersionInfo::FILEVERSION,
        packed_version,
    );
    res.set_version_info(
        winresource::VersionInfo::PRODUCTVERSION,
        packed_version,
    );
    if let Err(err) = res.compile() {
        println!("cargo:warning=failed to compile Windows resources: {err}");
    }
}
