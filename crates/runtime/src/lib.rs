//! Private ABI for generated, single-threaded, straight-line programs.
//! A handle is an index into the current thread's arena. No interior
//! pointers escape a call. The arena is released on finish or thread exit.
use kakoi_core::ir::{Op, Value};
use std::{
    cell::RefCell,
    io::{self, Write},
};

thread_local! {
    static ARENA:RefCell<Vec<Value>>=const {RefCell::new(Vec::new())};
}

fn store(value: Value) -> u64 {
    ARENA.with_borrow_mut(|a| {
        let id = a.len();
        a.push(value);
        id as u64
    })
}

/// # Safety
/// The caller supplies a non-null pointer to a generated immutable UTF-8
/// global containing at least len bytes, live throughout this call. The
/// arena owns a copy of the value, including for empty strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn koi_v1_literal(ptr: *const u8, len: usize, kind: u8) -> u64 {
    // SAFETY: the backend emits a trailing byte even for zero-length data.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let s = std::str::from_utf8(bytes).expect("bad literal encoding");
    store(match kind {
        0 => Value::Int(s.parse().expect("bad integer")),
        1 => Value::Bool(s.parse().expect("bad boolean")),
        2 => Value::String(s.into()),
        _ => unreachable!("bad literal type"),
    })
}

macro_rules! export {
    ($symbol:ident,$op:ident,$($arg:ident),+) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $symbol($($arg:u64),+)->u64{
            let value=ARENA.with_borrow(|a|Op::$op.eval(&[$(&a[$arg as usize]),+]));
            store(value.expect("invalid generated operation"))
        }
    };
}
export!(koi_v1_neg, Neg, x);
export!(koi_v1_not, Not, x);
export!(koi_v1_add, Add, x, y);
export!(koi_v1_sub, Sub, x, y);
export!(koi_v1_mul, Mul, x, y);
export!(koi_v1_div, Div, x, y);
export!(koi_v1_rem, Rem, x, y);
export!(koi_v1_eq, Eq, x, y);
export!(koi_v1_ne, Ne, x, y);
export!(koi_v1_lt, Lt, x, y);
export!(koi_v1_le, Le, x, y);
export!(koi_v1_gt, Gt, x, y);
export!(koi_v1_ge, Ge, x, y);
export!(koi_v1_wrap, Wrap, x, lo, hi);

fn output(result: io::Result<()>) {
    if let Err(e) = result {
        let (code, message) = kakoi_core::output_failure(e);
        // Reporting is best effort. A second I/O failure must not unwind
        // through the native ABI or replace the original exit status.
        let _ = writeln!(io::stderr().lock(), "{message}");
        std::process::exit(code.into())
    }
}

/// Native programs enter through the generated C main, bypassing Rust's
/// normal SIGPIPE setup. Let writes report EPIPE just as the interpreter does.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_init() {
    // SAFETY: called once by main before any program output or threads.
    // SIG_IGN is a system disposition, with no Rust callback or borrowed data.
    // It remains in effect for the lifetime of this standalone executable.
    if unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) } == libc::SIG_ERR {
        output(Err(io::Error::last_os_error()));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_print(id: u64, space: u8) {
    ARENA.with_borrow(|a| {
        let prefix = if space == 0 { "" } else { " " };
        output(write!(io::stdout().lock(), "{prefix}{}", a[id as usize]));
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_line() {
    output(writeln!(io::stdout().lock()))
}
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_finish() {
    ARENA.with_borrow_mut(Vec::clear);
    output(io::stdout().flush())
}
