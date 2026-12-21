//! Structural checks for the ELF64 subset produced by llc and the host
//! linker. Read fixed-size records only, without loading the runtime or
//! executing the product. All offsets and sizes from the file are untrusted.
use super::Emit;
use std::{fs::File, io, os::unix::fs::FileExt};

fn u16_at(record: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(record[offset..offset + 2].try_into().unwrap())
}

fn u32_at(record: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(record[offset..offset + 4].try_into().unwrap())
}

fn u64_at(record: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(record[offset..offset + 8].try_into().unwrap())
}

pub(super) fn valid(file: &File, kind: Emit) -> io::Result<bool> {
    let len = file.metadata()?.len();
    let fits = |offset: u64, size: u64| offset <= len && size <= len - offset;
    let mut h = [0; 64];
    file.read_exact_at(&mut h, 0)?;
    // ELF64, little-endian, current version, EM_X86_64.
    if !h.starts_with(b"\x7fELF\x02\x01\x01")
        || u16_at(&h, 18) != 62
        || u32_at(&h, 20) != 1
        || u16_at(&h, 52) != 64
        || !matches!((kind, u16_at(&h, 16)), (Emit::Obj, 1) | (Emit::Exe, 2 | 3))
    {
        return Ok(false);
    }

    // An llc object needs a section table and a file-backed code section.
    // Linked images may omit section headers entirely.
    let sections = u64_at(&h, 40);
    let count = u64::from(u16_at(&h, 60));
    let has_sections = sections != 0 || count != 0;
    if (kind == Emit::Obj || has_sections)
        && (sections < 64 || count == 0 || u16_at(&h, 58) != 64 || !fits(sections, count * 64))
    {
        return Ok(false);
    }
    if kind == Emit::Obj {
        let mut code = false;
        for i in 0..count {
            let mut s = [0; 64];
            file.read_exact_at(&mut s, sections + i * 64)?;
            let ty = u32_at(&s, 4);
            let size = u64_at(&s, 32);
            // SHT_NOBITS has no file content.
            if ty != 8 && !fits(u64_at(&s, 24), size) {
                return Ok(false);
            }
            code |= ty == 1 && u64_at(&s, 8) & 4 != 0 && size != 0;
        }
        return Ok(code);
    }

    // ET_DYN also describes shared libraries. Require a nonzero entry
    // backed by bytes in an executable PT_LOAD segment, even for PIE.
    let entry = u64_at(&h, 24);
    let ph = u64_at(&h, 32);
    let count = u64::from(u16_at(&h, 56));
    if entry == 0 || ph < 64 || u16_at(&h, 54) != 56 || !fits(ph, count * 56) {
        return Ok(false);
    }
    let mut mapped = false;
    for i in 0..count {
        let mut p = [0; 56];
        file.read_exact_at(&mut p, ph + i * 56)?;
        if u32_at(&p, 0) == 1 {
            let addr = u64_at(&p, 16);
            let size = u64_at(&p, 32);
            if size > u64_at(&p, 40) || !fits(u64_at(&p, 8), size) {
                return Ok(false);
            }
            mapped |= u32_at(&p, 4) & 1 != 0 && entry >= addr && entry - addr < size;
        }
    }
    Ok(mapped)
}
