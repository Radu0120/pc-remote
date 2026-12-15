//! Writes the exe's Windows resources (icon, manifest, version info) as a .res file and hands it to the linker.
//! Done by hand so the build needs no rc.exe (the Windows SDK isn't required to build PC Remote).
//! Group icon 1 is the exe's icon in Explorer and the tray icon (`tray_icon::Icon::from_resource(1, …)`).

use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="PCRemote" version="1.0.0.0"/>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>
"#;

fn pad4(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 { v.push(0); }
}

/// One entry of a 32-bit .res file, with numeric type and name.
fn resource(out: &mut Vec<u8>, ty: u16, id: u16, flags: u16, lang: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // header size
    out.extend([0xFF, 0xFF]); out.extend(ty.to_le_bytes());
    out.extend([0xFF, 0xFF]); out.extend(id.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // data version
    out.extend(flags.to_le_bytes());
    out.extend(lang.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // version
    out.extend(0u32.to_le_bytes()); // characteristics
    out.extend(data);
    pad4(out);
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|c| c.to_le_bytes()).collect()
}

/// A VS_VERSIONINFO-style block: wLength, wValueLength, wType, key, padding, value, padding, children.
fn block(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(value_len.to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(utf16z(key));
    pad4(&mut b);
    b.extend(value);
    for c in children { pad4(&mut b); b.extend(c); }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn version_info(version: &str) -> Vec<u8> {
    let n: Vec<u16> = version.split('.').map(|p| p.parse().unwrap_or(0)).chain([0, 0, 0, 0]).take(4).collect();
    let (ms, ls) = (((n[0] as u32) << 16) | n[1] as u32, ((n[2] as u32) << 16) | n[3] as u32);
    let mut fixed = Vec::new();
    for v in [0xFEEF04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004 /* VOS_NT_WINDOWS32 */, 1 /* VFT_APP */, 0, 0, 0] {
        fixed.extend(v.to_le_bytes());
    }
    let string = |k: &str, v: &str| block(k, &utf16z(v), (v.encode_utf16().count() + 1) as u16, true, &[]);
    let strings = [
        string("CompanyName", "radu0120"),
        string("FileDescription", "PC Remote"),
        string("FileVersion", version),
        string("InternalName", "pc-remote"),
        string("LegalCopyright", "Copyright (c) radu0120. MIT licence."),
        string("OriginalFilename", "pc-remote.exe"),
        string("ProductName", "PC Remote"),
        string("ProductVersion", version),
    ];
    let table = block("040904B0", &[], 0, true, &strings);
    let sfi = block("StringFileInfo", &[], 0, true, &[table]);
    let translation = [0x09u8, 0x04, 0xB0, 0x04];
    let var = block("Translation", &translation, 4, false, &[]);
    let vfi = block("VarFileInfo", &[], 0, true, &[var]);
    block("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[sfi, vfi])
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }

    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut res = Vec::new();
    resource(&mut res, 0, 0, 0, 0, &[]); // the empty first entry every .res starts with
    let mut group = vec![0, 0, 1, 0];
    group.extend((count as u16).to_le_bytes());
    for i in 0..count {
        let e = &ico[6 + i * 16..6 + i * 16 + 16];
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        let id = (i + 1) as u16;
        resource(&mut res, RT_ICON, id, 0x1010, LANG_EN_US, &ico[offset..offset + size]);
        group.extend(&e[0..12]); // width, height, colours, reserved, planes, bit count, bytes in res
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, RT_GROUP_ICON, 1, 0x1030, LANG_EN_US, &group);
    resource(&mut res, RT_VERSION, 1, 0x0030, LANG_EN_US, &version_info(&env::var("CARGO_PKG_VERSION").unwrap()));
    resource(&mut res, RT_MANIFEST, 1, 0x0030, LANG_EN_US, MANIFEST.as_bytes());

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("pc-remote.res");
    fs::write(&out, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
