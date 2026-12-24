//! Mach-O 64-bit little-endian structure checks for native Apple output.
use super::{
    Emit,
    artifact::{fits, read_at, u32_at, u64_at},
    target::Arch,
};
use std::io::{self, Read, Seek};

pub(super) fn valid<R: Read + Seek>(
    file: &mut R,
    len: u64,
    kind: Emit,
    arch: Arch,
) -> io::Result<bool> {
    if len < 32 {
        return Ok(false);
    }
    let mut h = [0; 32];
    read_at(file, 0, &mut h)?;
    let cpu = match arch {
        Arch::X86_64 => 0x0100_0007,
        Arch::Aarch64 => 0x0100_000c,
    };
    let filetype = if kind == Emit::Obj { 1 } else { 2 };
    let ncmds = u32_at(&h, 16);
    let commands = u64::from(u32_at(&h, 20));
    if u32_at(&h, 0) != 0xfeed_facf
        || u32_at(&h, 4) != cpu
        || u32_at(&h, 12) != filetype
        || ncmds == 0
        || !fits(len, 32, commands)
    {
        return Ok(false);
    }
    let end = 32 + commands;
    let mut offset = 32_u64;
    let mut code = false;
    let mut entry = None;
    let mut executable = Vec::new();
    for _ in 0..ncmds {
        if !fits(end, offset, 8) {
            return Ok(false);
        }
        let mut prefix = [0; 8];
        read_at(file, offset, &mut prefix)?;
        let command = u32_at(&prefix, 0);
        let size = u64::from(u32_at(&prefix, 4));
        if size < 8 || !fits(end, offset, size) {
            return Ok(false);
        }
        if command == 0x19 {
            // LC_SEGMENT_64
            if size < 72 {
                return Ok(false);
            }
            let mut segment = [0; 72];
            read_at(file, offset, &mut segment)?;
            let fileoff = u64_at(&segment, 40);
            let filesize = u64_at(&segment, 48);
            let nsects = u64::from(u32_at(&segment, 64));
            if !fits(len, fileoff, filesize) || nsects > (size - 72) / 80 {
                return Ok(false);
            }
            if kind == Emit::Exe && u32_at(&segment, 60) & 4 != 0 && filesize != 0 {
                executable.push((fileoff, filesize));
            }
            if kind == Emit::Obj {
                for i in 0..nsects {
                    let mut section = [0; 80];
                    read_at(file, offset + 72 + i * 80, &mut section)?;
                    let size = u64_at(&section, 40);
                    let data = u64::from(u32_at(&section, 48));
                    // Zero-fill sections occupy memory but have no file bytes.
                    let section_type = u32_at(&section, 64) & 0xff;
                    let zero_fill = matches!(section_type, 1 | 0xc | 0x12);
                    if !zero_fill && !fits(len, data, size) {
                        return Ok(false);
                    }
                    code |= !zero_fill && section[..16].starts_with(b"__text\0") && size != 0;
                }
            }
        } else if command == 0x8000_0028 {
            // LC_MAIN
            if size < 24 {
                return Ok(false);
            }
            let mut main = [0; 24];
            read_at(file, offset, &mut main)?;
            entry = Some(u64_at(&main, 8));
        }
        offset += size;
    }
    if offset != end {
        return Ok(false);
    }
    if kind == Emit::Obj {
        return Ok(code);
    }
    Ok(entry.is_some_and(|at| {
        executable
            .iter()
            .any(|&(start, size)| at >= start && at - start < size)
    }))
}
