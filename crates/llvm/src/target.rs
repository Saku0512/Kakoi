//! Native release targets. The layouts match the corresponding Rust target
//! specifications; LLVM IR and the Rust runtime must agree on the ABI.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Elf,
    MachO,
    Pe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub triple: &'static str,
    pub layout: &'static str,
    pub format: Format,
    pub arch: Arch,
    pub object_extension: &'static str,
    pub executable_extension: &'static str,
    pub runtime_archive: &'static str,
    pub assembly_entry: &'static str,
    pub linker: &'static str,
}

const X86_ELF: &str =
    "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";
const ARM_ELF: &str =
    "e-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32";
const X86_MACHO: &str =
    "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";
const ARM_MACHO: &str = "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32";
const X86_PE: &str =
    "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";

impl Target {
    pub const ALL: [Self; 7] = [
        Self::new(
            "x86_64-unknown-linux-gnu",
            X86_ELF,
            Format::Elf,
            Arch::X86_64,
        ),
        Self::new(
            "aarch64-unknown-linux-gnu",
            ARM_ELF,
            Format::Elf,
            Arch::Aarch64,
        ),
        Self::new(
            "x86_64-unknown-linux-musl",
            X86_ELF,
            Format::Elf,
            Arch::X86_64,
        ),
        Self::new(
            "aarch64-unknown-linux-musl",
            ARM_ELF,
            Format::Elf,
            Arch::Aarch64,
        ),
        Self::new(
            "x86_64-apple-darwin",
            X86_MACHO,
            Format::MachO,
            Arch::X86_64,
        ),
        Self::new(
            "aarch64-apple-darwin",
            ARM_MACHO,
            Format::MachO,
            Arch::Aarch64,
        ),
        Self::new("x86_64-pc-windows-msvc", X86_PE, Format::Pe, Arch::X86_64),
    ];

    const fn new(triple: &'static str, layout: &'static str, format: Format, arch: Arch) -> Self {
        let (object_extension, executable_extension, runtime_archive, assembly_entry, linker) =
            match format {
                Format::Elf => ("o", "", "libkakoi_runtime.a", "main:", "cc"),
                Format::MachO => ("o", "", "libkakoi_runtime.a", "_main:", "clang"),
                Format::Pe => ("obj", "exe", "kakoi_runtime.lib", "main:", "clang"),
            };
        Self {
            triple,
            layout,
            format,
            arch,
            object_extension,
            executable_extension,
            runtime_archive,
            assembly_entry,
            linker,
        }
    }

    pub fn from_parts(os: &str, arch: &str, abi: &str) -> Result<Self, String> {
        let index = match (os, arch, abi) {
            ("linux", "x86_64", "gnu") => 0,
            ("linux", "aarch64", "gnu") => 1,
            ("linux", "x86_64", "musl") => 2,
            ("linux", "aarch64", "musl") => 3,
            ("macos", "x86_64", "") => 4,
            ("macos", "aarch64", "") => 5,
            ("windows", "x86_64", "msvc") => 6,
            _ => {
                return Err(format!(
                    "unsupported native host {arch}-{os}-{abi}; Kakoi v0.2.0 supports the seven release targets listed in ROADMAP.md"
                ));
            }
        };
        Ok(Self::ALL[index])
    }

    pub fn host() -> Result<Self, String> {
        let abi = if cfg!(target_env = "musl") {
            "musl"
        } else if cfg!(target_env = "gnu") {
            "gnu"
        } else if cfg!(target_env = "msvc") {
            "msvc"
        } else {
            ""
        };
        Self::from_parts(std::env::consts::OS, std::env::consts::ARCH, abi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_release_targets_and_unsupported_hosts() {
        let cases = [
            ("linux", "x86_64", "gnu"),
            ("linux", "aarch64", "gnu"),
            ("linux", "x86_64", "musl"),
            ("linux", "aarch64", "musl"),
            ("macos", "x86_64", ""),
            ("macos", "aarch64", ""),
            ("windows", "x86_64", "msvc"),
        ];
        for (i, (os, arch, abi)) in cases.into_iter().enumerate() {
            let target = Target::from_parts(os, arch, abi).unwrap();
            assert_eq!(target, Target::ALL[i]);
            assert!(!target.layout.is_empty());
        }
        for (os, arch, abi) in [
            ("windows", "aarch64", "msvc"),
            ("windows", "x86_64", "gnu"),
            ("linux", "i686", "gnu"),
            ("freebsd", "x86_64", ""),
        ] {
            assert!(
                Target::from_parts(os, arch, abi)
                    .unwrap_err()
                    .contains("unsupported native host")
            );
        }
    }
}
