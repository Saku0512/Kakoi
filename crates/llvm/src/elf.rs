//! Structural checks for the ELF64 subset produced by llc and the host
//! linker. Read fixed-size records only, without loading the runtime or
//! executing the product. All offsets and sizes from the file are untrusted.
use super::{
    Emit,
    artifact::{read_at, u16_at, u32_at, u64_at},
    target::Arch,
};
use std::io::{self, Read, Seek};

pub(super) fn valid<R: Read + Seek>(
    file: &mut R,
    len: u64,
    kind: Emit,
    arch: Arch,
) -> io::Result<bool> {
    let fits = |offset, size| super::artifact::fits(len, offset, size);
    if len < 64 {
        return Ok(false);
    }
    let mut h = [0; 64];
    read_at(file, 0, &mut h)?;
    let machine = match arch {
        Arch::X86_64 => 62,
        Arch::Aarch64 => 183,
    };
    // ELF64, little-endian, current version, native machine.
    if !h.starts_with(b"\x7fELF\x02\x01\x01")
        || u16_at(&h, 18) != machine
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
            read_at(file, sections + i * 64, &mut s)?;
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
        read_at(file, ph + i * 56, &mut p)?;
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
