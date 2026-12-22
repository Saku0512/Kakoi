//! Private ABI for generated, single-threaded programs.
//! A handle is an index into the current thread's arena. No interior
//! pointers escape a call. Edges stage live values before the arena is recycled.
use kakoi_core::ir::{Op, Value};
use std::{
    cell::RefCell,
    io::{self, Write},
};

thread_local! {
    static ARENA:RefCell<Vec<Value>>=const {RefCell::new(Vec::new())};
    static INCOMING:RefCell<Vec<Value>>=const {RefCell::new(Vec::new())};
}

fn store(value: Value) -> u64 {
    ARENA.with_borrow_mut(|a| {
        let id = a.len();
        a.push(value);
        id as u64
    })
}

/// Branch on the Boolean payload, never the numeric handle.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_condition(id: u64) -> u8 {
    ARENA.with_borrow(|arena| match arena[id as usize] {
        Value::Bool(value) => u8::from(value),
        _ => unreachable!("verified Boolean condition"),
    })
}

/// Stage arguments from the old arena. Repeated or permuted arguments
/// must all observe the same predecessor state, including on a back edge.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_stage(id: u64) {
    let value = ARENA.with_borrow(|a| a[id as usize].clone());
    INCOMING.with_borrow_mut(|next| next.push(value));
}

/// The first N handles in the new arena are its N parameters in order.
/// Recycling both buffers bounds retained slots by block size, not trips.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_enter() {
    ARENA.with_borrow_mut(|a| {
        a.clear();
        INCOMING.with_borrow_mut(|next| std::mem::swap(a, next));
    });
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

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_char(scalar: u32) -> u64 {
    store(Value::Char(
        char::from_u32(scalar).expect("verified character literal"),
    ))
}

macro_rules! export {
    ($symbol:ident,$op:ident,$($arg:ident),+) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $symbol($($arg:u64),+)->u64{
            let value=ARENA.with_borrow(|a|Op::$op.eval(&[$(&a[$arg as usize]),+]));
            match value {
                Ok(value) => store(value),
                Err(code) => {
                    // Hand-built IR can be structurally valid but divide by zero.
                    // Never unwind across the native ABI.
                    output(io::stdout().flush());
                    let _ = writeln!(io::stderr().lock(), "Kakoi runtime error: {code}");
                    std::process::exit(1)
                }
            }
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
export!(koi_v1_clamp, Clamp, x, lo, hi);
export!(koi_v1_bounce, Bounce, x, lo, hi);
export!(koi_v1_scalar_rank, ScalarRank, x);
export!(koi_v1_byte_count, ByteCount, x);
export!(koi_v1_starts_with, StartsWith, x, p);
export!(koi_v1_ends_with, EndsWith, x, p);
export!(koi_v1_both, Both, x, y);
export!(koi_v1_scalar_count, ScalarCount, x);
export!(koi_v1_between, Between, x, lo, hi);
export!(koi_v1_either, Either, x, y);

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
    INCOMING.with_borrow_mut(Vec::clear);
    output(io::stdout().flush())
}

// An arithmetic failure terminates the native process. Isolate it so a
// panic, successful return or signal is distinguishable from the contract.
#[test]
fn zero_divisor_stops_the_native_process() {
    const MODE: &str = "KAKOI_TEST_ZERO_DIVISOR";
    if let Ok(mode) = std::env::var(MODE) {
        let one = store(Value::Int(1.into()));
        let zero = store(Value::Int(0.into()));
        koi_v1_print(one, 0);
        koi_v1_line();
        if mode == "div" {
            koi_v1_div(one, zero);
        } else {
            koi_v1_rem(one, zero);
        }
        panic!("arithmetic failure returned to generated code");
    }
    for mode in ["div", "rem"] {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "zero_divisor_stops_the_native_process",
                "--nocapture",
            ])
            .env(MODE, mode)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1), "{result:?}");
        assert!(result.stdout.ends_with(b"1\n"));
        assert_eq!(result.stderr, b"Kakoi runtime error: ZeroDivisor\n");
    }
}

#[test]
fn edges_transfer_in_parallel_and_release_dead_values() {
    store(Value::Bool(true));
    store(Value::Bool(false));
    for _ in 0..1000 {
        store(Value::Int(99.into()));
        let first = koi_v1_condition(0);
        koi_v1_stage(1);
        koi_v1_stage(0);
        koi_v1_stage(0);
        koi_v1_enter();
        assert_eq!(koi_v1_condition(0), 1 - first);
        assert_eq!(koi_v1_condition(1), first);
        assert_eq!(koi_v1_condition(2), first);
        assert_eq!(ARENA.with_borrow(Vec::len), 3);
        assert_eq!(INCOMING.with_borrow(Vec::len), 0);
    }
    koi_v1_enter();
    assert_eq!(ARENA.with_borrow(Vec::len), 0);
    store(Value::Bool(true));
    koi_v1_finish();
    assert_eq!(ARENA.with_borrow(Vec::len), 0);
}
