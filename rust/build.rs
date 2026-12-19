// Embed the original multi-resolution icon without an external resource compiler.
// x86-64 COFF .rsrc: type -> numeric id -> language -> IMAGE_RESOURCE_DATA_ENTRY.
use std::{env, fs, path::PathBuf};
fn w16(buf: &mut [u8], at: usize, n: u16) {
    buf[at..at + 2].copy_from_slice(&n.to_le_bytes())
}
fn w32(buf: &mut [u8], at: usize, n: u32) {
    buf[at..at + 4].copy_from_slice(&n.to_le_bytes())
}
fn alloc(b: &mut Vec<u8>, n: usize) -> usize {
    let p = b.len();
    b.resize((p + n + 3) & !3, 0);
    p
}
fn directory(b: &mut Vec<u8>, n: usize) -> usize {
    let p = alloc(b, 16 + 8 * n);
    w16(b, p + 14, n as _);
    p
}
fn entry(b: &mut [u8], p: usize, i: usize, id: usize, target: usize, subdir: bool) {
    w32(b, p + 16 + i * 8, id as u32);
    w32(
        b,
        p + 20 + i * 8,
        target as u32 | if subdir { 1 << 31 } else { 0 },
    );
}
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    if !env::var("TARGET").unwrap().starts_with("x86_64-pc-windows") {
        return;
    }
    let ico = fs::read("icon.ico").unwrap();
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    let mut images = vec![];
    for i in 0..count {
        let e = &ico[6 + i * 16..22 + i * 16];
        group.extend(&e[..12]);
        group.extend(((i + 1) as u16).to_le_bytes());
        let n = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
        let pos = u32::from_le_bytes(e[12..].try_into().unwrap()) as usize;
        images.push(&ico[pos..pos + n]);
    }
    let mut data = Vec::new();
    let mut rel = Vec::new();
    let root = directory(&mut data, 2);
    let mut parts = vec![];
    for (j, (kind, list)) in [(3, images), (14, vec![group.as_slice()])]
        .into_iter()
        .enumerate()
    {
        let dir = directory(&mut data, list.len());
        entry(&mut data, root, j, kind, dir, true);
        for (i, blob) in list.into_iter().enumerate() {
            let lang = directory(&mut data, 1);
            entry(&mut data, dir, i, i + 1, lang, true);
            let leaf = alloc(&mut data, 16);
            entry(&mut data, lang, 0, 0x804, leaf, false);
            parts.push((leaf, blob));
        }
    }
    for (leaf, blob) in parts {
        let p = alloc(&mut data, blob.len());
        data[p..p + blob.len()].copy_from_slice(blob);
        w32(&mut data, leaf, p as _);
        w32(&mut data, leaf + 4, blob.len() as _);
        rel.extend((leaf as u32).to_le_bytes());
        rel.extend([0, 0, 0, 0, 3, 0]);
    }
    let mut obj = vec![0; 60];
    w16(&mut obj, 0, 0x8664);
    w16(&mut obj, 2, 1);
    w32(&mut obj, 8, (60 + data.len() + rel.len()) as _);
    w32(&mut obj, 12, 1);
    obj[20..25].copy_from_slice(b".rsrc");
    w32(&mut obj, 36, data.len() as _);
    w32(&mut obj, 40, 60);
    w32(&mut obj, 44, (60 + data.len()) as _);
    w16(&mut obj, 52, (rel.len() / 10) as _);
    w32(&mut obj, 56, 0x40300040);
    obj.extend(data);
    obj.extend(rel);
    obj.extend(b".rsrc\0\0\0");
    obj.extend([0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 4, 0, 0, 0]);
    let file = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.obj");
    fs::write(&file, obj).unwrap();
    println!("cargo:rustc-link-arg={}", file.display());
}
