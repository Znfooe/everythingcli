//! Generate just our own build-time Windows icon and VERSIONINFO resources.
//! No resource compiler, prebuilt .ico or network download is needed.
//! Layouts: https://learn.microsoft.com/windows/win32/menurc/resourceheader
//! https://learn.microsoft.com/windows/win32/menurc/resdir
//! https://learn.microsoft.com/windows/win32/menurc/vs-versioninfo
mod logo;
use std::{env, fs, path::PathBuf};
fn words(data: &mut Vec<u8>, items: &[u16]) {
    data.extend(items.iter().flat_map(|v| v.to_le_bytes()));
}
fn dwords(data: &mut Vec<u8>, items: &[u32]) {
    data.extend(items.iter().flat_map(|v| v.to_le_bytes()));
}
fn align(data: &mut Vec<u8>) {
    data.resize(data.len().next_multiple_of(4), 0);
}
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn resource(dst: &mut Vec<u8>, kind: u16, id: u16, body: &[u8]) {
    dwords(dst, &[body.len() as u32, 32]);
    words(dst, &[0xffff, kind, 0xffff, id, 0, 0]);
    if kind != 0 {
        words(dst, &[0x1030, 0x804]);
    } else {
        words(dst, &[0; 2]);
    }
    dwords(dst, &[0, 0]);
    dst.extend_from_slice(body);
    align(dst);
}

// String lengths use UTF-16 code units; binary lengths are byte counts.
fn block(name: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = vec![];
    let unit = if text { 2 } else { 1 };
    words(&mut data, &[0, (value.len() / unit) as u16, text.into()]);
    data.extend(utf16(name));
    align(&mut data);
    data.extend(value);
    for child in children {
        align(&mut data);
        data.extend(child);
    }
    let len = u16::try_from(data.len()).unwrap();
    data[..2].copy_from_slice(&len.to_le_bytes());
    data
}
fn version(product: &str, desc: &str, filename: &str) -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let number = |s: &str| s.parse::<u16>().unwrap() as u32;
    let high =
        (number(env!("CARGO_PKG_VERSION_MAJOR")) << 16) | number(env!("CARGO_PKG_VERSION_MINOR"));
    let low = number(env!("CARGO_PKG_VERSION_PATCH")) << 16;
    let mut fixed = Vec::new();
    dwords(
        &mut fixed,
        &[
            0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
        ],
    );
    let entries = [
        ("FileDescription", desc),
        ("FileVersion", version),
        ("OriginalFilename", filename),
        ("ProductName", product),
        ("ProductVersion", version),
    ]
    .map(|(k, v)| block(k, true, &utf16(v), &[]));
    let strings = block("080404b0", true, &[], &entries);
    let lang = block("Translation", false, &[4, 8, 0xb0, 4], &[]);
    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            block("StringFileInfo", true, &[], &[strings]),
            block("VarFileInfo", true, &[], &[lang]),
        ],
    )
}
fn icons(data: &mut Vec<u8>, label: bool) {
    let sizes = [16u32, 24, 32, 48, 64];
    let mut group = Vec::new();
    words(&mut group, &[0, 1, sizes.len() as u16]);
    for (index, n) in sizes.into_iter().enumerate() {
        let id = index as u16 + 1;
        let mut dib = Vec::new();
        dwords(
            &mut dib,
            &[40, n, n * 2, 0x0020_0001, 0, n * n * 4, 0, 0, 0, 0],
        );
        let rgba = logo::rgba(n, label);
        for row in rgba.chunks_exact(n as usize * 4).rev() {
            for p in row.as_chunks::<4>().0 {
                dib.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        // The icon's monochrome AND mask has DWORD-aligned rows.
        dib.resize(dib.len() + (n.div_ceil(32) * 4 * n) as usize, 0);
        resource(data, 3, id, &dib);
        group.extend([n as u8, n as u8, 0, 0]);
        words(&mut group, &[1, 32]);
        dwords(&mut group, &[dib.len() as u32]);
        words(&mut group, &[id]);
    }
    resource(data, 14, 101, &group);
}
fn main() {
    println!("cargo:rerun-if-changed=packaging");
    println!("cargo:rerun-if-changed=Cargo.toml");
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/platform/apple");
        cc::Build::new()
            .file("src/platform/apple/automation.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("ec_automation");
        for framework in [
            "ApplicationServices",
            "AppKit",
            "CoreGraphics",
            "Foundation",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        if env::var_os("CARGO_FEATURE_SAMPLE").is_some() {
            cc::Build::new()
                .cargo_metadata(false)
                .file("src/platform/apple/labeldesk.m")
                .flag("-fobjc-arc")
                .flag("-fblocks")
                .compile("ec_labeldesk");
        }
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for (bin, product, description, filename, feature) in [
        (
            "everythingcli",
            "everythingcli",
            "everythingcli 命令行工具",
            "everythingcli.exe",
            "",
        ),
        (
            "everythingcli-desktop",
            "everythingcli",
            "everythingcli 软件接入与动作管理",
            "everythingcli-desktop.exe",
            "DESKTOP",
        ),
        (
            "labeldesk",
            "LabelDesk",
            "LabelDesk 标签编辑器",
            "LabelDesk.exe",
            "SAMPLE",
        ),
    ] {
        if !feature.is_empty() && env::var_os(format!("CARGO_FEATURE_{feature}")).is_none() {
            continue;
        }
        let mut data = Vec::new();
        resource(&mut data, 0, 0, &[]);
        icons(&mut data, bin == "labeldesk");
        resource(&mut data, 16, 1, &version(product, description, filename));
        let file = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{bin}.res"));
        fs::write(&file, data).unwrap();
        println!("cargo:rustc-link-arg-bin={bin}={}", file.display());
    }
}
