//! Reproducible, bounded front-end properties. No unbounded recursion,
//! filesystem inputs or nondeterministic seed selection.
use kakoi_core::{Kind, Span, check_all, scan};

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
        assert_eq!(actual.unwrap().1, expected);
    }
}

#[test]
fn generated_bytes_expressions_and_mutations() {
    let seed = std::env::var("KAKOI_SEED")
        .unwrap_or_else(|_| "317".into())
        .parse::<u64>()
        .unwrap();
    let count = std::env::var("KAKOI_CASES")
        .unwrap_or_else(|_| "256".into())
        .parse::<usize>()
        .unwrap();
    assert!(seed != 0 && (1..=100_000).contains(&count));
    const INSERT: &[u8] = b"(){}[];/+*=!\t\r\n";
    let mut rng = Rng(seed);
    // Keep the historical mutation stream reproducible. A separate stream
    // produces programs that must succeed, even if every mutation is invalid.
    let mut valid = Rng(seed.rotate_left(17));
    for i in 0..count {
        let expr = rng.expression(4);
        let src =
            format!("type T=int[-8..8]=>wrap;fn main(){{var x=2;print({expr});}}").into_bytes();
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
            "type T=int[-8..8]=>wrap;fn main(){{let x={a};let y={b};let n=(x-y)*(x+y);print(n,T(n),x<y);}}"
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
            let src = format!("fn main(){{let a={}{suffix};}}", atom.repeat(n + extra));
            let result = check_all(src.as_bytes());
            if extra == 0 {
                result.unwrap();
            } else {
                let errors = result.unwrap_err();
                assert_eq!(errors.len(), 1);
                assert_eq!(errors[0].code, "ResourceLimit");
                assert_eq!(errors[0].phase, 0);
            }
        }
    }
}

#[test]
fn integer_work_budgets_apply_to_computed_values() {
    // Nineteen squarings leave 2^524288, still inside the per-value limit.
    // Negation leaves its magnitude unchanged but consumes 524289 bits.
    let prefix = format!("fn main(){{var x=2;{}", "x=x*x;".repeat(19));
    let valid = format!("{prefix}{}}}", "x=-x;".repeat(125));
    check_all(valid.as_bytes()).unwrap();
    for extra in ["x=x*x;".to_owned(), "x=-x;".repeat(126)] {
        let src = format!("{prefix}{extra}}}");
        let errors = check_all(src.as_bytes()).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "ResourceLimit");
    }
}
