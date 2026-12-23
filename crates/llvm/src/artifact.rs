//! Bounds-checked readers for native object and executable formats.
use super::{
    Emit,
    target::{Format, Target},
};
use std::io::{self, Read, Seek, SeekFrom};

pub(super) fn fits(len: u64, offset: u64, size: u64) -> bool {
    offset <= len && size <= len - offset
}

pub(super) fn read_at<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    bytes: &mut [u8],
) -> io::Result<()> {
    reader.seek(SeekFrom::Start(offset))?;
    reader.read_exact(bytes)
}

pub(super) fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}
pub(super) fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
pub(super) fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

pub(super) fn valid<R: Read + Seek>(
    reader: &mut R,
    len: u64,
    kind: Emit,
    target: Target,
) -> io::Result<bool> {
    match target.format {
        Format::Elf => super::elf::valid(reader, len, kind, target.arch),
        Format::MachO => super::macho::valid(reader, len, kind, target.arch),
        Format::Pe => super::pe::valid(reader, len, kind, target.arch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn set16(bytes: &mut [u8], at: usize, value: u16) {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn set32(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn set64(bytes: &mut [u8], at: usize, value: u64) {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn elf(arch: super::super::target::Arch, kind: Emit) -> Vec<u8> {
        let object = kind == Emit::Obj;
        let mut bytes = vec![0; if object { 193 } else { 121 }];
        bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        set16(&mut bytes, 16, if object { 1 } else { 2 });
        set16(
            &mut bytes,
            18,
            if arch == super::super::target::Arch::X86_64 {
                62
            } else {
                183
            },
        );
        set32(&mut bytes, 20, 1);
        set16(&mut bytes, 52, 64);
        if object {
            set64(&mut bytes, 40, 64);
            set16(&mut bytes, 58, 64);
            set16(&mut bytes, 60, 2);
            set32(&mut bytes, 128 + 4, 1);
            set64(&mut bytes, 128 + 8, 4);
            set64(&mut bytes, 128 + 24, 192);
            set64(&mut bytes, 128 + 32, 1);
        } else {
            set64(&mut bytes, 24, 0x400000);
            set64(&mut bytes, 32, 64);
            set16(&mut bytes, 54, 56);
            set16(&mut bytes, 56, 1);
            set32(&mut bytes, 64, 1);
            set32(&mut bytes, 68, 5);
            set64(&mut bytes, 72, 120);
            set64(&mut bytes, 80, 0x400000);
            set64(&mut bytes, 96, 1);
            set64(&mut bytes, 104, 1);
        }
        bytes
    }

    fn macho(arch: super::super::target::Arch, kind: Emit) -> Vec<u8> {
        let object = kind == Emit::Obj;
        let mut bytes = vec![0; if object { 185 } else { 129 }];
        set32(&mut bytes, 0, 0xfeed_facf);
        set32(
            &mut bytes,
            4,
            if arch == super::super::target::Arch::X86_64 {
                0x0100_0007
            } else {
                0x0100_000c
            },
        );
        set32(&mut bytes, 12, if object { 1 } else { 2 });
        set32(&mut bytes, 16, if object { 1 } else { 2 });
        set32(&mut bytes, 20, if object { 152 } else { 96 });
        set32(&mut bytes, 32, 0x19);
        set32(&mut bytes, 36, if object { 152 } else { 72 });
        set64(&mut bytes, 32 + 40, if object { 184 } else { 128 });
        set64(&mut bytes, 32 + 48, 1);
        if object {
            set32(&mut bytes, 32 + 64, 1);
            bytes[104..111].copy_from_slice(b"__text\0");
            set64(&mut bytes, 104 + 40, 1);
            set32(&mut bytes, 104 + 48, 184);
        } else {
            set32(&mut bytes, 32 + 60, 5);
            set32(&mut bytes, 104, 0x8000_0028);
            set32(&mut bytes, 108, 24);
            set64(&mut bytes, 112, 128);
        }
        bytes
    }

    fn pe(kind: Emit) -> Vec<u8> {
        let object = kind == Emit::Obj;
        let mut bytes = vec![0; if object { 61 } else { 153 }];
        let coff = if object {
            0
        } else {
            bytes[..2].copy_from_slice(b"MZ");
            set32(&mut bytes, 60, 64);
            bytes[64..68].copy_from_slice(b"PE\0\0");
            68
        };
        set16(&mut bytes, coff, 0x8664);
        set16(&mut bytes, coff + 2, 1);
        if !object {
            set16(&mut bytes, coff + 16, 24);
            set16(&mut bytes, coff + 18, 2);
            set16(&mut bytes, coff + 20, 0x20b);
            set32(&mut bytes, coff + 36, 0x1000);
        }
        let section = if object { 20 } else { 112 };
        let raw = if object { 60 } else { 152 };
        set32(&mut bytes, section + 8, 1);
        set32(&mut bytes, section + 12, 0x1000);
        set32(&mut bytes, section + 16, 1);
        set32(&mut bytes, section + 20, raw);
        set32(
            &mut bytes,
            section + 36,
            if object { 0x20 } else { 0x2000_0020 },
        );
        bytes
    }

    fn accepts(bytes: &[u8], kind: Emit, target: Target) -> bool {
        valid(&mut Cursor::new(bytes), bytes.len() as u64, kind, target).unwrap()
    }

    #[test]
    fn native_headers_reject_wrong_architecture_kind_and_truncation() {
        for target in Target::ALL {
            for kind in [Emit::Obj, Emit::Exe] {
                let bytes = match target.format {
                    Format::Elf => elf(target.arch, kind),
                    Format::MachO => macho(target.arch, kind),
                    Format::Pe => pe(kind),
                };
                assert!(accepts(&bytes, kind, target), "{} {kind:?}", target.triple);
                assert!(!accepts(
                    &bytes,
                    if kind == Emit::Obj {
                        Emit::Exe
                    } else {
                        Emit::Obj
                    },
                    target
                ));
                assert!(!accepts(&bytes[..bytes.len() - 1], kind, target));
                let mut wrong = bytes.clone();
                let machine = match target.format {
                    Format::Elf => 18,
                    Format::MachO => 4,
                    Format::Pe if kind == Emit::Obj => 0,
                    Format::Pe => 68,
                };
                wrong[machine] ^= 1;
                assert!(!accepts(&wrong, kind, target));
            }
        }
        assert!(!accepts(
            &elf(super::super::target::Arch::X86_64, Emit::Obj),
            Emit::Obj,
            Target::ALL[1]
        ));
        assert!(!accepts(
            &macho(super::super::target::Arch::X86_64, Emit::Exe),
            Emit::Exe,
            Target::ALL[5]
        ));
    }
}
