//! COFF object and PE32+ executable checks for x86-64 MSVC output.
use super::{
    Emit,
    artifact::{fits, read_at, u16_at, u32_at},
    target::Arch,
};
use std::io::{self, Read, Seek};

pub(super) fn valid<R: Read + Seek>(
    file: &mut R,
    len: u64,
    kind: Emit,
    arch: Arch,
) -> io::Result<bool> {
    if arch != Arch::X86_64 {
        return Ok(false);
    }
    let coff = if kind == Emit::Exe {
        if len < 64 {
            return Ok(false);
        }
        let mut dos = [0; 64];
        read_at(file, 0, &mut dos)?;
        if &dos[..2] != b"MZ" {
            return Ok(false);
        }
        let nt = u64::from(u32_at(&dos, 60));
        if !fits(len, nt, 24) {
            return Ok(false);
        }
        let mut signature = [0; 4];
        read_at(file, nt, &mut signature)?;
        if &signature != b"PE\0\0" {
            return Ok(false);
        }
        nt + 4
    } else {
        0
    };
    if !fits(len, coff, 20) {
        return Ok(false);
    }
    let mut header = [0; 20];
    read_at(file, coff, &mut header)?;
    let sections = u64::from(u16_at(&header, 2));
    let optional = u64::from(u16_at(&header, 16));
    if u16_at(&header, 0) != 0x8664 || sections == 0 {
        return Ok(false);
    }
    let entry = if kind == Emit::Exe {
        if optional < 24 || u16_at(&header, 18) & 0x0002 == 0 || !fits(len, coff + 20, optional) {
            return Ok(false);
        }
        let mut prefix = [0; 24];
        read_at(file, coff + 20, &mut prefix)?;
        if u16_at(&prefix, 0) != 0x20b || u32_at(&prefix, 16) == 0 {
            return Ok(false);
        }
        Some(u64::from(u32_at(&prefix, 16)))
    } else {
        if optional != 0 {
            return Ok(false);
        }
        None
    };
    let table = coff + 20 + optional;
    if !fits(len, table, sections * 40) {
        return Ok(false);
    }
    let mut code = false;
    let mut entry_in_code = false;
    for i in 0..sections {
        let mut section = [0; 40];
        read_at(file, table + i * 40, &mut section)?;
        let raw_size = u64::from(u32_at(&section, 16));
        let raw = u64::from(u32_at(&section, 20));
        if raw_size != 0 && !fits(len, raw, raw_size) {
            return Ok(false);
        }
        let flags = u32_at(&section, 36);
        code |= flags & 0x20 != 0 && raw_size != 0;
        if let Some(entry) = entry {
            let rva = u64::from(u32_at(&section, 12));
            let virtual_size = u64::from(u32_at(&section, 8));
            entry_in_code |= flags & 0x2000_0000 != 0
                && raw_size != 0
                && entry >= rva
                && entry - rva < raw_size.min(virtual_size);
        }
    }
    Ok(if kind == Emit::Obj {
        code
    } else {
        entry_in_code
    })
}
