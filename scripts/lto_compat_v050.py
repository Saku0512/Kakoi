"""Record whether the packaged Rust runtime can participate in LLVM LTO.

This is an inventory of the actual archive, not a promise that a linker can
perform cross-language LTO. A native object in the archive prevents whole
archive LLVM optimization across Kakoi-generated code and the Rust runtime.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess


BITCODE = (b"BC\xc0\xde", b"\xde\xc0\x17\x0b")
MACHO = (b"\xfe\xed\xfa\xce", b"\xce\xfa\xed\xfe", b"\xfe\xed\xfa\xcf",
         b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xbe\xba\xfe\xca")
COFF_MACHINES = {b"\x4c\x01", b"\x64\x86", b"\x64\xaa", b"\xc4\x01"}


def archive_members(data):
    if not data.startswith(b"!<arch>\n"):
        raise ValueError("expected an ordinary static archive")
    offset = 8
    while offset < len(data):
        if offset + 60 > len(data) or data[offset + 58:offset + 60] != b"`\n":
            raise ValueError("invalid archive member header")
        header = data[offset:offset + 60]
        try:
            size = int(header[48:58].strip())
        except ValueError as error:
            raise ValueError("invalid archive member size") from error
        if size < 0:
            raise ValueError("negative archive member size")
        offset += 60
        if offset + size > len(data):
            raise ValueError("truncated archive member")
        name = header[:16].decode("ascii", errors="replace").strip()
        payload = data[offset:offset + size]
        offset += size + size % 2
        if name in ("/", "//", "/SYM64/") or name.startswith("__.SYMDEF"):
            continue
        if name.startswith("#1/"):
            try:
                length = int(name[3:])
            except ValueError as error:
                raise ValueError("invalid BSD archive name") from error
            if length <= 0 or length > len(payload):
                raise ValueError("invalid BSD archive name length")
            embedded_name = payload[:length].decode("ascii", errors="replace")
            payload = payload[length:]
            if embedded_name.startswith("__.SYMDEF"):
                continue
        yield payload
    if offset != len(data):
        raise ValueError("invalid archive padding")


def classify(payload):
    if payload.startswith(BITCODE):
        return "llvm_bitcode"
    if payload.startswith(b"\x7fELF") or payload.startswith(MACHO):
        return "native_object"
    if payload[:2] in COFF_MACHINES or payload.startswith(b"\x00\x00\xff\xff"):
        return "native_object"
    return "other"


def tool_version(command):
    return subprocess.check_output(command, text=True, stderr=subprocess.STDOUT, timeout=20).strip()


def llvm_major(output):
    match = re.search(r"LLVM version:?\s*(\d+)", output, re.I)
    return int(match.group(1)) if match else None


def opt_tool():
    llvm_bin = os.environ.get("KAKOI_LLVM_BIN")
    suffix = ".exe" if os.name == "nt" else ""
    names = ("opt", "opt-19", "opt19") if llvm_bin else ("opt-19", "opt19", "opt")
    for name in names:
        executable = name + suffix
        candidate = Path(llvm_bin) / executable if llvm_bin else shutil.which(executable)
        if candidate is None or (llvm_bin and not candidate.is_file()):
            continue
        try:
            banner = tool_version([str(candidate), "--version"])
        except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired):
            continue
        if re.search(r"\bLLVM version:?\s*19\.1\.7(?:\s|$)", banner):
            return str(candidate)
    raise FileNotFoundError("LLVM opt 19.1.7 was not found under KAKOI_LLVM_BIN or on PATH")


def report(runtime, target):
    data = runtime.read_bytes()
    counts = {"llvm_bitcode": 0, "native_object": 0, "other": 0}
    for payload in archive_members(data):
        counts[classify(payload)] += 1
    if not sum(counts.values()):
        raise ValueError("runtime archive contains no object members")
    rustc = tool_version(["rustc", "-vV"])
    llvm = tool_version([opt_tool(), "--version"])
    rust_major, opt_major = llvm_major(rustc), llvm_major(llvm)
    # Even an all-bitcode archive needs a matching linker plugin, SDK and ABI.
    # This flag only answers the narrower archive/toolchain prerequisite.
    prerequisite = (counts["native_object"] == counts["other"] == 0
                    and rust_major is not None and rust_major == opt_major)
    return {"schema": 1, "target": target, "runtime_sha256": hashlib.sha256(data).hexdigest(),
            "member_count": sum(counts.values()), "members": counts,
            "rustc_vv": rustc, "opt_version": llvm,
            "rust_llvm_major": rust_major, "kakoi_llvm_major": opt_major,
            "cross_module_lto_archive_prerequisite": prerequisite,
            "boundary": "The current linker consumes Kakoi's native object and Rust's static archive. "
                        "Runtime-only Cargo LTO does not optimize across that boundary."}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = report(args.runtime, args.target)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"{args.target}: {result['members']}; archive prerequisite: "
          f"{result['cross_module_lto_archive_prerequisite']}")


if __name__ == "__main__":
    main()
