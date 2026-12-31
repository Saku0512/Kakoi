//! Private ABI for generated, single-threaded programs.
//! A handle is an index into the current thread's arena. No interior
//! pointers escape a call. Edges stage live values before the arena is recycled.
#![deny(unsafe_op_in_unsafe_fn)]
use kakoi_core::{
    ir::{ArrayType, Leaf, MAX_CALL_FRAMES, Op, Value},
    sampling::{Choices, Population},
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    io::{self, Write},
};

#[derive(Clone, Debug)]
enum Slot {
    Small(i64),
    Other(Value),
}

impl Slot {
    fn from_value(value: Value) -> Self {
        if let Value::Int(n) = &value {
            if let Ok(n) = i64::try_from(n) {
                return Self::Small(n);
            }
        }
        Self::Other(value)
    }
    fn value(&self) -> Cow<'_, Value> {
        match self {
            Self::Small(n) => Cow::Owned(Value::Int((*n).into())),
            Self::Other(value) => Cow::Borrowed(value),
        }
    }
    fn into_value(self) -> Value {
        match self {
            Self::Small(n) => Value::Int(n.into()),
            Self::Other(value) => value,
        }
    }
}

// This state survives block transfers. Cache decoded populations by immutable
// global address and length, never the results of individual draws.
struct Draws {
    choices: Choices<'static>,
    populations: BTreeMap<(usize, usize), Population>,
}

thread_local! {
    static ARENA:RefCell<Vec<Slot>>=const {RefCell::new(Vec::new())};
    static INCOMING:RefCell<Vec<Slot>>=const {RefCell::new(Vec::new())};
    static FRAMES:RefCell<Vec<Vec<Slot>>>=const {RefCell::new(Vec::new())};
    static CALL_DEPTH: Cell<usize> = const { Cell::new(0) };
    static DRAWS: RefCell<Option<Draws>> = const { RefCell::new(None) };
    static PREDICATE_SCOPE: RefCell<Option<kakoi_core::ir::PredicateScope>> = const { RefCell::new(None) };
}

fn store(value: Value) -> u64 {
    store_slot(Slot::from_value(value))
}
fn store_slot(value: Slot) -> u64 {
    ARENA.with_borrow_mut(|a| {
        let id = a.len();
        a.push(value);
        id as u64
    })
}

/// Limit a borrow of a generated global to one synchronous decoder call.
///
/// # Safety
/// `ptr` must be non-null, valid for `len` readable bytes (including when
/// `len == 0`), and immutable for the duration of the callback. The byte
/// length must fit in `isize`. The higher-ranked callback cannot return a
/// reference borrowed from the input; decoded values must own their data.
unsafe fn with_global<T>(
    ptr: *const u8,
    len: usize,
    decode: impl for<'a> FnOnce(&'a [u8]) -> T,
) -> T {
    // SAFETY: the caller's generated-global contract supplies a live,
    // non-null readable region of exactly this length. u8 has alignment 1.
    decode(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Branch on the Boolean payload, never the numeric handle.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_condition(id: u64) -> u8 {
    ARENA.with_borrow(|arena| match &arena[id as usize] {
        Slot::Other(Value::Bool(value)) => u8::from(*value),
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

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_array(kind: u64, owner: u64, depth: u64) -> u64 {
    let leaf = match kind {
        0 => Leaf::Int,
        1 => Leaf::Bool,
        2 => Leaf::Char,
        3 => Leaf::String,
        4 => Leaf::Record(owner as usize),
        5 => Leaf::Enum(owner as usize),
        6 => Leaf::Float,
        7 => Leaf::Rational,
        _ => unreachable!("verified array element type"),
    };
    let items = INCOMING.with_borrow_mut(std::mem::take);
    store(Value::Array(
        ArrayType {
            leaf,
            depth: depth as usize,
        },
        items
            .into_iter()
            .map(Slot::into_value)
            .collect::<Vec<_>>()
            .into(),
    ))
}

/// Transfer a staged ordered field list into a new owned record value.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_record(owner: u64, count: u64) -> u64 {
    let fields = INCOMING.with_borrow_mut(std::mem::take);
    if fields.len() != count as usize {
        runtime_error("InternalError");
    }
    store(Value::Record(
        owner as usize,
        fields
            .into_iter()
            .map(Slot::into_value)
            .collect::<Vec<_>>()
            .into(),
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_field(id: u64, index: u64) -> u64 {
    let field = ARENA.with_borrow(|arena| {
        let Slot::Other(Value::Record(_, fields)) = &arena[id as usize] else {
            unreachable!("verified record selection")
        };
        fields[index as usize].clone()
    });
    store(field)
}

/// # Safety
/// `ptr` must be non-null, including when `len` is zero, and point to `len`
/// readable, immutable bytes of valid UTF-8 for the duration of the call.
/// `len` must fit in `isize`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn koi_v1_enum(owner: u64, ptr: *const u8, len: u64) -> u64 {
    let variant = unsafe {
        with_global(ptr, len as usize, |bytes| {
            std::str::from_utf8(bytes)
                .expect("generated enum variant is UTF-8")
                .to_owned()
        })
    };
    store(Value::Enum(owner as usize, variant.into()))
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

/// A generated call stages all arguments before moving the caller arena.
/// The caller's handles remain valid when the callee returns, even after
/// arbitrary block transfers and recursive calls in the callee.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_call_enter() {
    koi_v1_depth_enter();
    FRAMES.with_borrow_mut(|frames| {
        ARENA.with_borrow_mut(|arena| {
            frames.push(std::mem::take(arena));
            INCOMING.with_borrow_mut(|incoming| std::mem::swap(arena, incoming));
        });
    });
}

/// Move a returned value before releasing the callee's arena. A void call
/// returns a dummy handle which generated code must never read.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_call_leave(id: u64, has_value: u8) -> u64 {
    let result = if has_value == 0 {
        None
    } else {
        Some(ARENA.with_borrow_mut(|arena| arena.swap_remove(id as usize)))
    };
    ARENA.with_borrow_mut(|arena| {
        *arena = FRAMES.with_borrow_mut(|frames| frames.pop().expect("call frame"));
    });
    koi_v1_depth_leave();
    result.map_or(0, store_slot)
}

/// Native-only calls still count toward the interpreter's shared recursion
/// limit without moving or allocating an Arena frame.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_depth_enter() {
    CALL_DEPTH.with(|depth| {
        if depth.get() >= MAX_CALL_FRAMES {
            runtime_error("RecursionLimit");
        }
        depth.set(depth.get() + 1);
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_depth_leave() {
    CALL_DEPTH.with(|depth| depth.set(depth.get().checked_sub(1).expect("call depth")));
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_trap() -> ! {
    runtime_error("InternalError")
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_zero_divisor() -> ! {
    runtime_error("ZeroDivisor")
}

/// # Safety
/// The caller supplies a non-null pointer to a generated immutable UTF-8
/// global containing at least `len` bytes, live throughout this call, with
/// `len <= isize::MAX`. The backend emits an extra byte for empty literals.
/// The arena owns a copy of the value, including for empty strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn koi_v1_literal(ptr: *const u8, len: usize, kind: u8) -> u64 {
    // SAFETY: lower_with_seed emits an immutable global with len payload
    // bytes and a trailing byte, so the pointer is non-null even at len 0.
    let value = unsafe {
        with_global(ptr, len, |bytes| {
            let s = std::str::from_utf8(bytes).expect("bad literal encoding");
            if kind == 0 {
                if let Ok(n) = s.parse::<i64>() {
                    return Slot::Small(n);
                }
            }
            match kind {
                0 => Slot::from_value(Value::Int(s.parse().expect("bad integer"))),
                1 => Slot::Other(Value::Bool(s.parse().expect("bad boolean"))),
                2 => Slot::Other(Value::String(s.into())),
                3 => Slot::Other(Value::Rational(s.parse().expect("bad rational"))),
                _ => unreachable!("bad literal type"),
            }
        })
    };
    store_slot(value)
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_char(scalar: u32) -> u64 {
    store(Value::Char(
        char::from_u32(scalar).expect("verified character literal"),
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_char_scalar(id: u64) -> u32 {
    ARENA.with_borrow(|arena| match &arena[id as usize] {
        Slot::Other(Value::Char(value)) => u32::from(*value),
        _ => unreachable!("verified character representation"),
    })
}

/// Box a verified native Boolean only when it crosses an Arena ABI boundary.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_bool(value: u8) -> u64 {
    store(Value::Bool(value != 0))
}

/// Box a signed native-width integer. Width proofs are checked in the
/// representation plan before this conversion is emitted.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_i64(value: i64) -> u64 {
    store_slot(Slot::Small(value))
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_u64(value: u64) -> u64 {
    match i64::try_from(value) {
        Ok(value) => store_slot(Slot::Small(value)),
        Err(_) => store_slot(Slot::Other(Value::Int(value.into()))),
    }
}

/// These conversions are emitted only when the verified incoming block fact
/// proves the value fits. A failed conversion indicates invalid lowered IR.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_int_i64(id: u64) -> i64 {
    ARENA.with_borrow(|arena| match &arena[id as usize] {
        Slot::Small(value) => *value,
        Slot::Other(Value::Int(value)) => {
            i64::try_from(value).unwrap_or_else(|_| runtime_error("InternalError"))
        }
        _ => runtime_error("InternalError"),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_int_u64(id: u64) -> u64 {
    ARENA.with_borrow(|arena| match &arena[id as usize] {
        Slot::Small(value) => {
            u64::try_from(*value).unwrap_or_else(|_| runtime_error("InternalError"))
        }
        Slot::Other(Value::Int(value)) => {
            u64::try_from(value).unwrap_or_else(|_| runtime_error("InternalError"))
        }
        _ => runtime_error("InternalError"),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_float(bits: u64) -> u64 {
    store(Value::Float(kakoi_core::Binary64::new(f64::from_bits(
        bits,
    ))))
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_float_bits(id: u64) -> u64 {
    ARENA.with_borrow(|arena| match &arena[id as usize] {
        Slot::Other(Value::Float(value)) => value.get().to_bits(),
        _ => unreachable!("verified binary64 representation"),
    })
}

fn runtime_error(code: &str) -> ! {
    // Preserve prior output and never unwind through the native ABI.
    output(io::stdout().flush());
    let _ = writeln!(io::stderr().lock(), "Kakoi runtime error: {code}");
    std::process::exit(if code == "ResourceLimit" { 4 } else { 1 })
}

/// # Safety
/// The caller supplies a non-null pointer to an immutable generated global
/// containing at least `len` bytes, with `len <= isize::MAX`. The backend
/// emits an extra byte for empty populations. It stays live until
/// `koi_v1_finish` so its address cannot be reused for another population
/// during this execution. No concurrent mutation is permitted.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn koi_v1_draw(ptr: *const u8, len: usize) -> u64 {
    let value = DRAWS.with_borrow_mut(|state| {
        let draws = state.get_or_insert_with(|| Draws {
            choices: Choices::from_env(),
            populations: BTreeMap::new(),
        });
        let population = draws
            .populations
            .entry((ptr.addr(), len))
            .or_insert_with(|| {
                // SAFETY: lower_with_seed passes the exact payload size of
                // an immutable global that outlives this execution. The
                // decoder returns an owned value and retains no pointer.
                unsafe { with_global(ptr, len, Population::decode) }
                    .unwrap_or_else(|code| runtime_error(code))
            });
        draws.choices.draw(population)
    });
    store(value.unwrap_or_else(|code| runtime_error(code)))
}

fn small_operation(op: Op, args: &[&Slot]) -> Option<Result<Slot, &'static str>> {
    use Op::*;
    // Keep mixed-width operations in BigInt directly: materializing a second
    // BigInt for the machine operand adds an allocation at each transition.
    let mixed = match (op, args) {
        (Add, [Slot::Other(Value::Int(a)), Slot::Small(b)]) => Some(a + *b),
        (Add, [Slot::Small(a), Slot::Other(Value::Int(b))]) => Some(b + *a),
        (Sub, [Slot::Other(Value::Int(a)), Slot::Small(b)]) => Some(a - *b),
        (Sub, [Slot::Small(a), Slot::Other(Value::Int(b))]) => Some(*a - b),
        (Mul, [Slot::Other(Value::Int(a)), Slot::Small(b)]) => Some(a * *b),
        (Mul, [Slot::Small(a), Slot::Other(Value::Int(b))]) => Some(b * *a),
        (Div | Rem, [Slot::Other(Value::Int(_)), Slot::Small(0)]) => {
            return Some(Err("ZeroDivisor"));
        }
        (Div, [Slot::Other(Value::Int(a)), Slot::Small(b)]) => Some(a / *b),
        (Rem, [Slot::Other(Value::Int(a)), Slot::Small(b)]) => Some(a % *b),
        _ => None,
    };
    if let Some(value) = mixed {
        return Some(Ok(Slot::from_value(Value::Int(value))));
    }
    let result = match (op, args) {
        (Neg, [Slot::Small(a)]) => a.checked_neg().map(Slot::Small),
        (op, [Slot::Small(a), Slot::Small(b)]) => match op {
            Add => a.checked_add(*b).map(Slot::Small),
            Sub => a.checked_sub(*b).map(Slot::Small),
            Mul => a.checked_mul(*b).map(Slot::Small),
            Div | Rem if *b == 0 => return Some(Err("ZeroDivisor")),
            Div => a.checked_div(*b).map(Slot::Small),
            Rem => a.checked_rem(*b).map(Slot::Small),
            Eq => Some(Slot::Other(Value::Bool(a == b))),
            Ne => Some(Slot::Other(Value::Bool(a != b))),
            Lt => Some(Slot::Other(Value::Bool(a < b))),
            Le => Some(Slot::Other(Value::Bool(a <= b))),
            Gt => Some(Slot::Other(Value::Bool(a > b))),
            Ge => Some(Slot::Other(Value::Bool(a >= b))),
            _ => None,
        },
        _ => None,
    };
    result.map(Ok)
}

macro_rules! export {
    ($symbol:ident,$op:ident,$($arg:ident),+) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $symbol($($arg:u64),+)->u64{
            let value=ARENA.with_borrow(|a| {
                let args = [$(&a[$arg as usize]),+];
                if let Some(result) = small_operation(Op::$op, &args) { return result; }
                let values = args.map(|arg| arg.value());
                let refs = values.each_ref().map(|value| value.as_ref());
                Op::$op.eval(&refs).map(Slot::from_value)
            });
            store_slot(value.unwrap_or_else(|code| runtime_error(code)))
        }
    };
}
export!(koi_v1_index, Index, array, index);
export!(koi_v1_array_set, ArraySet, array, index, value);
export!(koi_v1_array_len, ArrayLen, array);
export!(koi_v1_array_unique, ArrayUnique, array);
export!(koi_v1_array_sorted_asc, ArraySortedAsc, array);
export!(koi_v1_array_sorted_desc, ArraySortedDesc, array);
export!(koi_v1_to_rational, ToRational, x);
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
export!(koi_v1_choose, Choose, condition, yes, no);
export!(koi_v1_scalar_rank, ScalarRank, x);
export!(koi_v1_byte_count, ByteCount, x);
export!(koi_v1_starts_with, StartsWith, x, p);
export!(koi_v1_ends_with, EndsWith, x, p);
export!(koi_v1_chars_in, CharsIn, x, p);
export!(koi_v1_pattern_matches, PatternMatches, x, p);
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

fn reset() {
    PREDICATE_SCOPE.with_borrow_mut(|scope| {
        scope.take();
    });
    ARENA.with_borrow_mut(Vec::clear);
    INCOMING.with_borrow_mut(Vec::clear);
    FRAMES.with_borrow_mut(Vec::clear);
    CALL_DEPTH.set(0);
    DRAWS.set(None);
}

#[cfg(unix)]
fn ignore_sigpipe() -> io::Result<()> {
    // SAFETY: init runs on the generated main thread before program output
    // or worker threads. SIG_IGN installs no Rust callback and remains the
    // process disposition until this standalone executable terminates.
    if unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) } == libc::SIG_ERR {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(unix))]
fn ignore_sigpipe() -> io::Result<()> {
    // There is no POSIX SIGPIPE disposition on Windows. Write failures still
    // flow through output() as ordinary I/O errors.
    Ok(())
}

/// Native programs enter through the generated C main, bypassing Rust's
/// normal SIGPIPE setup. Let writes report EPIPE just as the interpreter does.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_init() {
    reset();
    DRAWS.set(Some(Draws {
        choices: Choices::from_env(),
        populations: BTreeMap::new(),
    }));
    output(ignore_sigpipe());
}

/// The emitted instruction count bounds the number of retained descriptors.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_predicate_scope(instructions: u64) {
    PREDICATE_SCOPE.with_borrow_mut(|scope| {
        scope.take();
        *scope = Some(kakoi_core::ir::predicate_scope(
            usize::try_from(instructions).unwrap_or(usize::MAX),
        ));
    });
}

/// Generated only for seeded runs, once after init and before any draw.
/// An older archive without this symbol must fail to link rather than
/// silently select the default stream.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_seed(seed: u64) {
    DRAWS.set(Some(Draws {
        choices: Choices::seeded_from_env(seed),
        populations: BTreeMap::new(),
    }));
}

/// Bind a trace to the compiled program before its first draw.
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_trace_program(id: u64) {
    DRAWS.with_borrow_mut(|state| {
        let draws = state.get_or_insert_with(|| Draws {
            choices: Choices::from_env(),
            populations: BTreeMap::new(),
        });
        draws
            .choices
            .bind_program(id)
            .unwrap_or_else(|code| runtime_error(code));
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_print(id: u64, space: u8) {
    ARENA.with_borrow(|a| {
        let prefix = if space == 0 { "" } else { " " };
        match &a[id as usize] {
            Slot::Small(n) => output(write!(io::stdout().lock(), "{prefix}{n}")),
            Slot::Other(value) => output(write!(io::stdout().lock(), "{prefix}{value}")),
        }
    });
}
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_line() {
    output(writeln!(io::stdout().lock()))
}
#[unsafe(no_mangle)]
pub extern "C" fn koi_v1_finish() {
    DRAWS.with_borrow_mut(|state| {
        if let Some(draws) = state.as_mut() {
            draws
                .choices
                .finish()
                .unwrap_or_else(|code| runtime_error(code));
        }
    });
    reset();
    output(io::stdout().flush())
}

#[test]
fn draws_continue_across_edges_and_restart_on_init() {
    const CHILD: &str = "KAKOI_TEST_DRAW_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let bytes = Population::Bool.encode();
        // SAFETY: the same immutable buffer stays live for both executions.
        let draw = || unsafe { koi_v1_draw(bytes.as_ptr(), bytes.len()) };
        koi_v1_init();
        assert_eq!(koi_v1_condition(draw()), 0);
        koi_v1_init();
        assert_eq!(koi_v1_condition(draw()), 0);
        koi_v1_enter();
        let second = draw();
        assert_eq!(koi_v1_condition(second), 1);
        // A pending write without a newline must survive the failure.
        koi_v1_print(second, 0);
        draw();
        panic!("exhausted choice stream returned to generated code");
    }
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "draws_continue_across_edges_and_restart_on_init",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("KAKOI_TEST_RANKS", "0,1")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert!(result.stdout.ends_with(b"true"));
    assert_eq!(result.stderr, b"Kakoi runtime error: ChoiceExhausted\n");
}

#[test]
fn literal_owns_utf8_and_accepts_an_empty_global() {
    let mut source = "海🐚".as_bytes().to_vec();
    // SAFETY: source is live and immutable for the duration of this call.
    let id = unsafe { koi_v1_literal(source.as_ptr(), source.len(), 2) };
    source.fill(0);
    assert_eq!(
        ARENA.with_borrow(|a| a[id as usize].value().into_owned()),
        Value::String("海🐚".into())
    );

    // SAFETY: the trailing byte gives the zero-length global a valid address.
    let empty = unsafe { koi_v1_literal([0].as_ptr(), 0, 2) };
    assert_eq!(
        ARENA.with_borrow(|a| a[empty as usize].value().into_owned()),
        Value::String("".into())
    );
    koi_v1_finish();
    assert_eq!(ARENA.with_borrow(Vec::len), 0);
}

#[test]
fn malformed_population_exits_with_runtime_error() {
    const CHILD: &str = "KAKOI_TEST_INVALID_POPULATION_CHILD";
    if std::env::var_os(CHILD).is_some() {
        koi_v1_init();
        let bytes = b"!";
        // SAFETY: the byte array is immutable and live through this call.
        unsafe { koi_v1_draw(bytes.as_ptr(), bytes.len()) };
        panic!("invalid population returned to generated code");
    }
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "malformed_population_exits_with_runtime_error",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert_eq!(result.stderr, b"Kakoi runtime error: InvalidDomain\n");
}

#[test]
fn pattern_limit_stops_native_runtime_with_incomplete_status() {
    const CHILD: &str = "KAKOI_TEST_PATTERN_LIMIT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        koi_v1_init();
        let value = store(Value::String("a".into()));
        let pattern = store(Value::String("a{999999999999999999999}".into()));
        koi_v1_pattern_matches(value, pattern);
        panic!("limited pattern returned to generated code");
    }
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "pattern_limit_stops_native_runtime_with_incomplete_status",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(4), "{result:?}");
    assert_eq!(result.stderr, b"Kakoi runtime error: ResourceLimit\n");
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

#[test]
fn calls_preserve_caller_values_through_nested_returns_and_block_transfers() {
    reset();
    let large = store(Value::Int(
        "340282366920938463463374607431768211457".parse().unwrap(),
    ));
    let text = store(Value::String("海🐚".into()));
    koi_v1_stage(text);
    koi_v1_stage(large);
    koi_v1_call_enter();
    assert_eq!(ARENA.with_borrow(Vec::len), 2);
    koi_v1_stage(0);
    koi_v1_enter();
    assert_eq!(ARENA.with_borrow(Vec::len), 1);
    koi_v1_stage(0);
    koi_v1_call_enter();
    // Return an earlier slot with another live temporary after it.
    store(Value::Bool(false));
    let child = koi_v1_call_leave(0, 1);
    assert_eq!(
        ARENA.with_borrow(|a| a[child as usize].value().into_owned()),
        Value::String("海🐚".into())
    );
    let parent = koi_v1_call_leave(child, 1);
    assert_eq!(
        ARENA.with_borrow(|a| a[large as usize].value().into_owned()),
        Value::Int("340282366920938463463374607431768211457".parse().unwrap())
    );
    assert_eq!(
        ARENA.with_borrow(|a| a[parent as usize].value().into_owned()),
        Value::String("海🐚".into())
    );
    koi_v1_call_enter();
    assert_eq!(koi_v1_call_leave(0, 0), 0);
    assert_eq!(ARENA.with_borrow(Vec::len), 3);
    reset();
}

#[test]
fn small_integer_operations_promote_and_demote_exactly() {
    reset();
    let max = koi_v1_i64(i64::MAX);
    let one = koi_v1_i64(1);
    let large = koi_v1_add(max, one);
    ARENA.with_borrow(|a| assert!(matches!(&a[large as usize], Slot::Other(Value::Int(_)))));
    let back = koi_v1_sub(large, one);
    ARENA.with_borrow(|a| assert!(matches!(a[back as usize], Slot::Small(i64::MAX))));
    let min = koi_v1_i64(i64::MIN);
    let minus_one = koi_v1_i64(-1);
    let quotient = koi_v1_div(min, minus_one);
    let remainder = koi_v1_rem(min, minus_one);
    ARENA.with_borrow(|a| {
        assert_eq!(
            a[quotient as usize].value().to_string(),
            "9223372036854775808"
        );
        assert_eq!(a[remainder as usize].value().to_string(), "0");
    });
    assert_eq!(koi_v1_condition(koi_v1_lt(min, one)), 1);
    for large in ["-9223372036854775809", "9223372036854775808"] {
        let left = Slot::from_value(Value::Int(large.parse().unwrap()));
        for small in [-3, -1, 0, 1, 3] {
            let right = Slot::Small(small);
            for op in [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem] {
                if let Some(actual) = small_operation(op, &[&left, &right]) {
                    let expected = op.eval(&[left.value().as_ref(), right.value().as_ref()]);
                    assert_eq!(
                        actual.map(|slot| slot.into_value()),
                        expected,
                        "{op:?} {large} {small}"
                    );
                }
            }
        }
    }
    reset();
}
