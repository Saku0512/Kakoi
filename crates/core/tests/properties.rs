//! Reproducible, bounded front-end properties. No unbounded recursion,
//! filesystem inputs or nondeterministic seed selection.
use kakoi_core::{
    BigInt, Diagnostic, Kind, Span, check_all,
    integer_set::{IntegerSet, RankError},
    sampling::Choices,
    scan,
};
use std::collections::BTreeSet;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn index(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn bytes(&mut self) -> Vec<u8> {
        (0..self.index(129)).map(|_| self.next() as u8).collect()
    }
    fn expression(&mut self, depth: usize) -> String {
        const ATOMS: [&str; 9] = [
            "0",
            "1",
            "18446744073709551617",
            "false",
            "true",
            "x",
            "missing",
            "\"海🐚\"",
            "\"\\u{0}\"",
        ];
        const OPS: [&str; 10] = ["+", "-", "*", "/", "%", "<", "==", "!=", ">=", "<="];
        if depth == 0 || self.index(4) == 0 {
            return ATOMS[self.index(ATOMS.len())].into();
        }
        let left = self.expression(depth - 1);
        match self.index(8) {
            0 => format!("base({left})"),
            1 => format!("T({left})"),
            2 => format!("!({left})"),
            3 => format!("-({left})"),
            _ => format!(
                "({left} {} {})",
                OPS[self.index(OPS.len())],
                self.expression(depth - 1)
            ),
        }
    }
}

fn properties(input: &[u8], expected: Option<&[u8]>) {
    let scan_result = scan(input);
    if let Err(utf8) = std::str::from_utf8(input) {
        let diagnostic = scan_result.as_ref().unwrap_err();
        let start = utf8.valid_up_to();
        let end = utf8.error_len().map_or(input.len(), |len| start + len);
        assert_eq!(diagnostic.code, "InvalidEncoding");
        assert_eq!(diagnostic.span, Span(start, end));
    }
    if let Ok(tokens) = &scan_result {
        let mut cursor = 0;
        for (i, token) in tokens.iter().enumerate() {
            assert_eq!(token.kind == Kind::End, i + 1 == tokens.len());
            let Span(start, end) = token.span;
            assert_eq!(cursor, start);
            assert_eq!(&input[start..end], token.raw.as_bytes());
            assert_eq!(start == end, token.kind == Kind::End);
            cursor = end;
        }
        assert_eq!(cursor, input.len());
        assert_eq!(tokens.last().unwrap().kind, Kind::End);
    }
    let validate = || match check_all(input) {
        Err(errors) => {
            assert!(!errors.is_empty());
            if let Err(error) = &scan_result {
                assert_eq!(error, &errors[0]);
            }
            for d in &errors {
                for Span(a, b) in std::iter::once(d.span).chain(d.related.iter().map(|r| r.span)) {
                    assert!(a <= b && b <= input.len());
                    if let Ok(text) = std::str::from_utf8(input) {
                        assert!(text.get(a..b).is_some());
                    }
                }
            }
            Err(errors)
        }
        Ok(ir) => {
            assert!(scan_result.is_ok());
            ir.verify_source(std::str::from_utf8(input).unwrap())
                .unwrap();
            let mut out = vec![];
            ir.interpret(&mut out).unwrap();
            Ok((ir.to_string(), out))
        }
    };
    let actual = validate();
    assert_eq!(actual, validate());
    if let Some(expected) = expected {
        let src = std::str::from_utf8(input).unwrap();
        let (_, out) = actual.unwrap_or_else(|e| panic!("{src}: {e:?}"));
        assert_eq!(out, expected, "{src}");
    }
}

fn settings() -> (u64, usize) {
    let seed = std::env::var("KAKOI_SEED")
        .unwrap_or_else(|_| "317".into())
        .parse::<u64>()
        .unwrap();
    let count = std::env::var("KAKOI_CASES")
        .unwrap_or_else(|_| "256".into())
        .parse::<usize>()
        .unwrap();
    assert!(seed != 0 && (1..=100_000).contains(&count));
    (seed, count)
}

#[test]
fn generated_bytes_expressions_and_mutations() {
    let (seed, count) = settings();
    const INSERT: &[u8] = b"(){}[];/+*=!\t\r\n";
    let mut rng = Rng(seed);
    // Keep the historical mutation stream reproducible. A separate stream
    // produces programs that must succeed, even if every mutation is invalid.
    let mut valid = Rng(seed.rotate_left(17));
    for i in 0..count {
        let expr = rng.expression(4);
        let src = format!("type T is int[-8..8]=>wrap;fn main(){{let mut x:int=2;print({expr});}}")
            .into_bytes();
        let mut mutated = src.clone();
        let pos = rng.index(src.len());
        match rng.index(4) {
            0 => mutated.truncate(pos),
            1 => mutated[pos] = rng.next() as u8,
            2 => {
                mutated.remove(pos);
            }
            _ => mutated.insert(pos, INSERT[rng.index(INSERT.len())]),
        }
        // The intermediate result fits i128 even at both i32 extremes.
        let a = i128::from(valid.next() as i32);
        let b = i128::from(valid.next() as i32);
        let n = (a - b) * (a + b);
        let known = format!(
            "type T is int[-8..8]=>wrap;fn main(){{let x:int={a};let y:int={b};let n:int=(x-y)*(x+y);print(n,T(n),x<y);}}"
        );
        let expected = format!("{n} {} {}\n", (n + 8).rem_euclid(17) - 8, a < b);
        for (bytes, output) in [
            (src, None),
            (mutated, None),
            (rng.bytes(), None),
            (known.into_bytes(), Some(expected.as_bytes())),
        ] {
            if std::panic::catch_unwind(|| properties(&bytes, output)).is_err() {
                panic!("seed={seed} iteration={i} source bytes={bytes:?} expected={output:?}");
            }
        }
    }
}

#[test]
fn limits_distinguish_last_valid_input_from_exhaustion() {
    let mut tokens = "//\n".repeat(131072);
    assert_eq!(scan(tokens.as_bytes()).unwrap().len(), 262145);
    tokens.push(';');
    assert_eq!(scan(tokens.as_bytes()).unwrap_err().code, "ResourceLimit");
    for (atom, n) in [("0", 65536), ("!", 63)] {
        for extra in 0..=1 {
            let suffix = if atom == "!" { "true" } else { "" };
            let ty = if atom == "!" { "bool" } else { "int" };
            let src = format!(
                "fn main(){{let a:{ty}={}{suffix};}}",
                atom.repeat(n + extra)
            );
            if extra == 0 {
                check_all(src.as_bytes()).unwrap();
            } else {
                rejection(&src, "ResourceLimit", 0);
            }
        }
    }
}

#[test]
fn integer_work_budgets_apply_to_computed_values() {
    // Nineteen squarings leave 2^524288, still inside the per-value limit.
    // Negation leaves its magnitude unchanged but consumes 524289 bits.
    let prefix = format!("fn main(){{let mut x:int=2;{}", "x=x*x;".repeat(19));
    let valid = format!("{prefix}{}}}", "x=-x;".repeat(125));
    check_all(valid.as_bytes()).unwrap();
    for extra in ["x=x*x;".to_owned(), "x=-x;".repeat(126)] {
        let src = format!("{prefix}{extra}}}");
        rejection(&src, "ResourceLimit", 0);
    }
}

// Isolate each single-property reproducer from the rest of the stream.
// The reported case seed replays that input as the very first iteration.
fn generated(case: fn(&mut Rng)) {
    let (seed, count) = settings();
    let mut stream = Rng(seed);
    for i in 0..count {
        let case_seed = stream.0;
        stream = std::panic::catch_unwind(|| {
            let mut rng = Rng(case_seed);
            case(&mut rng);
            rng
        })
        .unwrap_or_else(|_| {
            panic!("seed={seed} iteration={i}; reproduce with KAKOI_SEED={case_seed} KAKOI_CASES=1")
        });
    }
}

type Interval = (i32, i32);

fn model(ranges: &[Interval]) -> (IntegerSet, BTreeSet<i32>) {
    let values = ranges.iter().flat_map(|&(a, b)| a..=b).collect();
    let set =
        IntegerSet::from_intervals(ranges.iter().map(|&(a, b)| (a.into(), b.into())).collect());
    (set, values)
}

fn disagreement(inputs: &[Vec<Interval>; 2]) -> Option<(&'static str, &'static str)> {
    let (a, x) = model(&inputs[0]);
    let (b, y) = model(&inputs[1]);
    for (op, set, values) in [
        ("union", a.union(&b), &x | &y),
        ("intersection", a.intersection(&b), &x & &y),
        ("difference", a.difference(&b), &x - &y),
    ] {
        let size = BigInt::from(values.len());
        if set.cardinality().as_ref() != Some(&size) {
            return Some((op, "cardinality"));
        }
        if set.select(&size) != Err(RankError::OutOfRange) {
            return Some((op, "past end"));
        }
        for (rank, value) in values.iter().enumerate() {
            if set.select(&rank.into()) != Ok((*value).into()) {
                return Some((op, "rank"));
            }
        }
        for n in -17..=17 {
            if set.contains(&n.into()) != values.contains(&n) {
                return Some((op, "membership"));
            }
        }
    }
    None
}

// On a mismatch, drop redundant intervals from either operand. Repeat because
// removing a range on one side can make a range on the other side redundant.
fn reduce(
    mut pair: [Vec<Interval>; 2],
    fails: impl Fn(&[Vec<Interval>; 2]) -> bool,
) -> [Vec<Interval>; 2] {
    loop {
        let mut changed = false;
        for side in 0..2 {
            for i in (0..pair[side].len()).rev() {
                let removed = pair[side].remove(i);
                if fails(&pair) {
                    changed = true;
                } else {
                    pair[side].insert(i, removed);
                }
            }
        }
        if !changed {
            return pair;
        }
    }
}

#[test]
fn reduction_preserves_the_trigger() {
    let pair = [vec![(-5, 0), (2, 4), (2, 4)], vec![(4, 7), (8, 8)]];
    let minimal = reduce(pair, |[x, y]| x.contains(&(2, 4)) && y.contains(&(4, 7)));
    assert_eq!(minimal, [vec![(2, 4)], vec![(4, 7)]]);
}

#[test]
fn generated_interval_algebra_and_ranks() {
    generated(|rng| {
        let pair = std::array::from_fn(|_| {
            (0..rng.index(7))
                .map(|_| (rng.index(33) as i32 - 16, rng.index(33) as i32 - 16))
                .collect()
        });
        if let Some(issue) = disagreement(&pair) {
            let minimal = reduce(pair.clone(), |p| disagreement(p) == Some(issue));
            panic!("{issue:?} inputs={pair:?} reduced={minimal:?}");
        }
    });
}

#[test]
fn ranks_across_a_huge_removed_interval() {
    // Two runs of length n and n+1. Never iterate over the represented values.
    let n = BigInt::from(1) << 4096usize;
    let whole = IntegerSet::from_intervals(vec![(-&n * 2, &n * 2)]);
    let gap = IntegerSet::from_intervals(vec![(-&n, &n - 1)]);
    let set = whole.difference(&gap);
    assert_eq!(set.cardinality(), Some(&n * 2 + 1));
    assert_eq!(set.select(&(&n - 1)), Ok(-&n - 1));
    assert_eq!(set.select(&n), Ok(n.clone()));
    assert_eq!(set.select(&(&n * 2)), Ok(&n * 2));
    assert_eq!(set.select(&(&n * 2 + 1)), Err(RankError::OutOfRange));
}

#[test]
fn corrections_with_huge_signed_endpoints() {
    // The bounce period is 4n. After two full periods the value one
    // beyond either endpoint reflects to one inside the interval.
    let n = BigInt::from(1) << 4096usize;
    let inside = &n - 1;
    let src = format!(
        "type B is int[-{n}..{n}]=>bounce;type C is int[-{n}..{n}]=>clamp;
         fn main(){{let n:int={n};print(B(n+1),B(-n-1),B(9*n+1),B(-9*n-1),C(n+1),C(-n-1));}}"
    );
    let want = format!("{inside} -{inside} {inside} -{inside} {n} -{n}\n");
    properties(src.as_bytes(), Some(want.as_bytes()));
}

// Step through successive reflections instead of computing a modular period.
fn bounce(mut x: i32, lo: i32, hi: i32) -> i32 {
    if lo == hi {
        return lo;
    }
    while x < lo || x > hi {
        x = if x < lo { 2 * lo - x } else { 2 * hi - x };
    }
    x
}

#[test]
fn generated_guarded_writes() {
    generated(|rng| {
        let lo = rng.index(13) as i32 - 8;
        let hi = lo + rng.index(8) as i32;
        let start = rng.index(41) as i32 - 20;
        let delta = rng.index(41) as i32 - 20;
        let a = rng.index(5) as i32 - 4;
        let b = rng.index(5) as i32;
        let k = rng.index(9) as i32 - 4;
        // Every generated interval contains zero, so the three forms agree.
        let guard = match rng.index(3) {
            0 => format!("x in int[{a}..{b}] && (x!={k} || x==0)"),
            1 => format!("!({a}>x || x>{b}) && !(x=={k} && x!=0)"),
            _ => format!("x==0 || (x!={k} && x>={a} && x<={b})"),
        };
        let src = format!(
            "type B is int[{lo}..{hi}]=>bounce;type C is int[{lo}..{hi}]=>clamp;
            fn main(){{let x:int=?int[-4..4];let mut y:B={start};let mut z:C={start};
            if({guard}){{
                let v:int[{a}..{b}]=x;
                if(v<0){{y+={delta};z+={delta};}}else{{y-={delta};z-={delta};}}
            }}else{{y=x;z=x;}}print(y,z);}}"
        );
        let program = check_all(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        for x in -4..=4 {
            let (mut y, mut z) = (bounce(start, lo, hi), start.clamp(lo, hi));
            if (a..=b).contains(&x) && (x != k || x == 0) {
                let step = if x < 0 { delta } else { -delta };
                y += step;
                z += step;
            } else {
                (y, z) = (x, x);
            }
            let mut out = vec![];
            program
                .interpret_with(&mut out, &mut Choices::from_ranks([(x + 4).into()]))
                .unwrap_or_else(|e| panic!("{src} x={x} rank={}: {e:?}", x + 4));
            let want = format!("{} {}\n", bounce(y, lo, hi), z.clamp(lo, hi));
            assert_eq!(out, want.as_bytes(), "{src} x={x}");
        }
    });
}

fn rejection(src: &str, code: &str, phase: u8) -> Diagnostic {
    let mut errors = check_all(src.as_bytes()).expect_err(src);
    assert_eq!(errors, check_all(src.as_bytes()).unwrap_err(), "{src}");
    assert_eq!(errors.len(), 1, "{src}: {errors:?}");
    let e = errors.remove(0);
    assert_eq!((e.code, e.phase), (code, phase), "{src}: {e:?}");
    e
}

#[test]
fn generated_nested_loop_ranks() {
    generated(|rng| {
        let mut points = || {
            let p: Vec<_> = (0..1 + rng.index(5))
                .map(|_| rng.index(11) as i32 - 5)
                .collect();
            let domain = p.iter().map(i32::to_string).collect::<Vec<_>>().join("|");
            (domain, p.into_iter().collect::<BTreeSet<_>>())
        };
        let (outer, xs) = points();
        let (inner, ys) = points();
        let mut want = String::new();
        let mut n = 0;
        for x in xs {
            for y in &ys {
                n += 1;
                want.push_str(&format!("{x} {y} {n}\n"));
            }
        }
        let src = format!(
            "fn main(){{let mut n:int[0..{n}]=0;for(i in int[{outer}]){{for(j in int[{inner}]){{n+=1;print(i,j,n);}}}}}}"
        );
        properties(src.as_bytes(), Some(want.as_bytes()));
        // Lower just the capacity. The first rejected update is rank k.
        let k = rng.index(n);
        let bad = src.replacen(&format!("0..{n}"), &format!("0..{k}"), 1);
        let e = rejection(&bad, "ConstraintViolation", 7);
        assert_eq!(e.span.0, bad.find("n+=").unwrap(), "{bad}");
        assert_eq!(e.evidence.unwrap().actual, (k + 1).to_string(), "{bad}");
        let ranks = [k / ys.len(), k % ys.len()];
        assert_eq!(
            e.related[0].message,
            format!("zero-based loop ranks {ranks:?}"),
            "{bad}"
        );
    });
}

#[test]
fn generated_unicode_refinements() {
    generated(|rng| {
        let mut word = || {
            const CHARS: &[char] = &[
                '\0',
                'e',
                'é',
                '\u{301}',
                '\u{d7ff}',
                '\u{e000}',
                '猫',
                '🌙',
                char::MAX,
            ];
            (0..rng.index(7))
                .map(|_| CHARS[rng.index(CHARS.len())])
                .collect::<String>()
        };
        let s = word();
        let other = word();
        let n = s.chars().count();
        let cut = rng.index(n + 1);
        let affix = match rng.index(3) {
            0 => s.chars().take(cut).collect(),
            1 => s.chars().skip(cut).collect(),
            _ => other,
        };
        let bytes = s.len();
        // Compare raw UTF-8 against rules encoded with scalar escapes.
        let text = s.replace('\0', r"\u{0}");
        let part = affix.escape_unicode();
        let src = format!(
            r#"fn main(){{let s:string[len:{n},bytes:{bytes}]="{text}";
            print(s,s in string[prefix:"{part}"],s in string[suffix:"{part}"]);}}"#
        );
        let want = format!("{s} {} {}\n", s.starts_with(&affix), s.ends_with(&affix));
        properties(src.as_bytes(), Some(want.as_bytes()));
        let bad = src.replace(&format!("bytes:{bytes}"), &format!("bytes:{}", bytes + 1));
        rejection(&bad, "ConstraintViolation", 6);
    });
}

#[test]
fn generated_expression_depth_boundary() {
    generated(|rng| {
        // Parentheses and negation both spend a parser level, but only one
        // increases the height of the expression tree.
        let mut prefix = String::new();
        let mut suffix = String::new();
        for _ in 0..63 {
            if rng.index(2) == 0 {
                prefix.push('!');
            } else {
                prefix.push('(');
                suffix.push(')');
            }
        }
        let src = format!("fn main(){{let x:bool={prefix}true{suffix};}}");
        check_all(src.as_bytes()).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        let bad = src.replace("true", "!true");
        let e = rejection(&bad, "ResourceLimit", 0);
        assert_eq!(e.span.0, bad.find("true").unwrap(), "{bad}");
    });
}
