# Rust and native ABI safety boundaries

This inventory covers first-party Rust code for the compiler v0.5.0 candidate. The language
proof does not prove the Rust compiler, generated LLVM code or private runtime
ABI memory-safe. Review this inventory again whenever a new native symbol,
pointer conversion, Rust `unsafe` operation or external interface is added.

| Boundary | Responsible code | Preconditions and result |
| --- | --- | --- |
| Native exports | `crates/runtime/src/lib.rs`, `koi_v1_*` | `#[unsafe(no_mangle)]` exports the private C ABI. The compiler structurally checks KIR before generated `main` passes handles, scalar values and calls in the declared order. A foreign object with invalid handles or types is outside this contract and can abort on a Rust panic. No Rust reference is passed across the ABI. |
| Literal global | `koi_v1_literal` and `with_global` in the runtime; `global_bytes` and `lower_with_seed` in `crates/llvm/src/lib.rs` | The backend emits a read-only global of `len + 1` bytes, including a trailing byte for empty input, and passes its address with its exact payload length. The pointer is non-null, readable, immutable and valid during the call; `len <= isize::MAX`. `with_global` borrows the bytes only within its decoder callback. The arena stores an owned integer, rational, Boolean or string. |
| Draw global | `koi_v1_draw` and `with_global` in the runtime; `global_bytes` and `lower_with_seed` in the backend | The same pointer and length conditions apply. The global stays live until `koi_v1_finish`. The cache key is its address and length: it assumes the address is not reused for different contents before reset. `Population::decode` owns its result and retains no byte slice. The choice stream is per execution; `koi_v1_init` and `koi_v1_finish` clear the cache and arenas. |
| Process signal disposition | `ignore_sigpipe` in the runtime on Unix | Generated `main` calls `koi_v1_init` before output and without worker threads. On Unix, `libc::signal(SIGPIPE, SIG_IGN)` installs no Rust callback or borrowed data. A failed call becomes an I/O error and terminates the process. The disposition lasts for the standalone executable. Windows has no signal call. |
| Windows file identity | `crates/platform/src/lib.rs`, `snapshot` | A live `File` owns the handle while `GetFileInformationByHandle` and `GetFileInformationByHandleEx(FileIdInfo)` write into correctly laid out structures. The volume and 128-bit ID identify hard links; failure is returned rather than accepting a file with unknown identity. Unix uses safe `MetadataExt` calls. |
| Windows OS entropy | `crates/platform/src/lib.rs`, `fill_random` | `BCryptGenRandom` writes only within a live mutable slice. `BCRYPT_USE_SYSTEM_PREFERRED_RNG` selects the OS provider and an error is returned on failure. Replay and controlled ranks do not call this boundary. Unix reads `/dev/urandom`. |

The runtime contains two `unsafe extern "C"` pointer entry points and two
raw operations: `slice::from_raw_parts` in the private unsafe helper
`with_global` and `libc::signal` in the safe helper `ignore_sigpipe`. Their call sites have
local safety arguments. The platform crate adds three Windows system calls
behind `cfg(windows)`, each with a local safety argument. There are no
first-party unsafe trait implementations.
`kakoi-core`, `kakoi-cli` (including both binaries) and `kakoi-llvm` forbid
unsafe code. The LLVM crate writes text IR and invokes pinned tools as child
processes; it does not call LLVM through Rust FFI. The runtime denies implicit
unsafe operations inside unsafe functions. Dependencies and system libraries
have their own implementation boundaries and are not covered by these lints.

The generated `main` initializes the arena, optionally seeds the choice
stream, and finishes after output. A block edge stages cloned values before
clearing the predecessor arena. A normal finish releases the arena, incoming
values and draw cache. An invalid encoded population or exhausted choice
exits with a runtime diagnostic; the operating system then reclaims the
process. Output is flushed before reporting a runtime failure. No reference
into an arena or generated global is retained across these operations.

Run `rg -n 'unsafe|extern "C"|no_mangle' crates` when reviewing a new boundary.
For each new operation, identify the producer of every pointer and handle,
prove its validity, ownership, aliasing and lifetime through cleanup, add a
local safety argument, and exercise both success and error paths. Run
`sh scripts/check.sh` for workspace and native tests, followed by the
candidate checks. The runtime unit tests cover owned UTF-8 literals, an
empty global, malformed populations, choice exhaustion, arithmetic failure,
block-edge cleanup and normal finish. Native integration tests cover the
matching runtime and generated ABI at every optimization level. These tests
give finite evidence, not a proof for all native programs.
