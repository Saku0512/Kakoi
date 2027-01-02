//! One choice stream per execution, shared by all draw sites.
//! Population size and rank stay arbitrary precision in both engines.
use crate::{
    BigInt,
    integer_set::IntegerSet,
    ir::{Type, Value},
};
use num_bigint::Sign;
use std::fmt::Write as _;
#[cfg(unix)]
use std::fs::File;
use std::{
    io::{self, Read, Write},
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Population {
    Int(Arc<IntegerSet>),
    Bool,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").expect("writing to String cannot fail");
        out
    })
}

/// Stable, non-security identity for a compiled source or KIR stream.
pub fn trace_fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

impl Population {
    pub fn ty(&self) -> Type {
        match self {
            Self::Int(_) => Type::Int,
            Self::Bool => Type::Bool,
        }
    }

    pub fn valid(&self) -> bool {
        match self {
            Self::Int(set) => set.minimum().is_some(),
            Self::Bool => true,
        }
    }

    /// Private LLVM global format. B represents both Booleans. Each I carries
    /// a closed run as two signed little-endian integers with u64 byte lengths.
    /// A final dot detects truncation even between runs.
    pub fn encode(&self) -> Vec<u8> {
        let Self::Int(set) = self else {
            return vec![b'B'];
        };
        let mut bytes = Vec::new();
        if self.valid() {
            for (lo, hi) in set.runs() {
                bytes.push(b'I');
                for n in [lo, &hi] {
                    let data = n.to_signed_bytes_le();
                    bytes.extend((data.len() as u64).to_le_bytes());
                    bytes.extend(data);
                }
            }
            bytes.push(b'.');
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        fn endpoint(input: &mut &[u8]) -> Option<BigInt> {
            let (len, rest) = input.split_first_chunk::<8>()?;
            let (data, tail) =
                rest.split_at_checked(usize::try_from(u64::from_le_bytes(*len)).ok()?)?;
            let n = BigInt::from_signed_bytes_le(data);
            if n.to_signed_bytes_le() != data {
                return None;
            }
            *input = tail;
            Some(n)
        }

        if bytes == b"B" {
            return Ok(Self::Bool);
        }
        let mut input = bytes.strip_suffix(b".").ok_or("InvalidDomain")?;
        let mut runs: Vec<(BigInt, BigInt)> = Vec::new();
        while let Some(rest) = input.strip_prefix(b"I") {
            input = rest;
            let lo = endpoint(&mut input).ok_or("InvalidDomain")?;
            let hi = endpoint(&mut input).ok_or("InvalidDomain")?;
            if lo > hi || runs.last().is_some_and(|(_, prev)| prev + 1u8 >= lo) {
                return Err("InvalidDomain");
            }
            runs.push((lo, hi));
        }
        if runs.is_empty() || !input.is_empty() {
            return Err("InvalidDomain");
        }
        Ok(Self::Int(Arc::new(IntegerSet::from_intervals(runs))))
    }
}

// SplitMix64 for reproducible runs. A seed selects the initial state.
// Expose a continuous byte stream so request sizes cannot discard bits
// from the next draw. Unseeded runs still use the operating system.
struct Replay {
    state: u64,
    word: u64,
    remaining: u8,
}

impl Replay {
    fn new(seed: u64) -> Self {
        Self {
            state: seed,
            word: 0,
            remaining: 0,
        }
    }

    fn next_word(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

impl Read for Replay {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        for byte in &mut *buf {
            if self.remaining == 0 {
                self.word = self.next_word();
                self.remaining = 8;
            }
            *byte = self.word as u8;
            self.word >>= 8;
            self.remaining -= 1;
        }
        Ok(buf.len())
    }
}

#[derive(Default)]
struct OsEntropy {
    #[cfg(unix)]
    file: Option<File>,
}

impl Read for OsEntropy {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        {
            let file = match &mut self.file {
                Some(file) => file,
                slot => slot.insert(File::open("/dev/urandom")?),
            };
            file.read(buf)
        }
        #[cfg(windows)]
        {
            kakoi_platform::fill_random(buf)?;
            return Ok(buf.len());
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = buf;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "OS entropy is unavailable",
            ))
        }
    }
}

enum Source<'a> {
    Entropy(Box<dyn Read + 'a>),
    // Retain invalid entries in position so unused suffixes have no effect.
    Ranks(Box<dyn Iterator<Item = Option<BigInt>> + 'a>),
    Trace(Box<dyn Iterator<Item = String> + 'a>),
    TraceError,
}

pub struct Choices<'a> {
    source: Source<'a>,
    record: Option<Box<dyn Write + 'a>>,
    record_path: Option<std::ffi::OsString>,
    model: bool,
    next: Option<Population>,
    visited: Vec<(Population, BigInt)>,
    program_id: Option<u64>,
}

impl<'a> Choices<'a> {
    /// An explicitly empty test stream is already exhausted. Only an absent
    /// variable selects the OS, which is opened on the first request for bits.
    pub fn from_env() -> Self {
        if let Some(path) = std::env::var_os("KAKOI_TRACE_IN") {
            return std::fs::read_to_string(path)
                .map(|input| Self::from_trace(input).with_env_record())
                .unwrap_or(Self {
                    source: Source::TraceError,
                    record: None,
                    record_path: None,
                    model: false,
                    next: None,
                    visited: Vec::new(),
                    program_id: None,
                });
        }
        match std::env::var_os("KAKOI_TEST_RANKS") {
            Some(s) => Self::parse_ranks(s.as_encoded_bytes()).with_env_record(),
            None => Self::from_reader(OsEntropy::default()).with_env_record(),
        }
    }

    pub fn seeded_from_env(seed: u64) -> Self {
        if let Some(path) = std::env::var_os("KAKOI_TRACE_IN") {
            std::fs::read_to_string(path)
                .map(|input| Self::from_trace(input).with_env_record())
                .unwrap_or(Self {
                    source: Source::TraceError,
                    record: None,
                    record_path: None,
                    model: false,
                    next: None,
                    visited: Vec::new(),
                    program_id: None,
                })
        } else {
            Self::from_seed(seed).with_env_record()
        }
    }

    fn with_env_record(mut self) -> Self {
        self.record_path = std::env::var_os("KAKOI_TRACE_OUT");
        self
    }

    pub fn from_trace(input: String) -> Self {
        let mut lines = input.lines();
        let source = if lines.next() == Some("KAKOI-TRACE-2") {
            Source::Trace(Box::new(
                lines.map(str::to_owned).collect::<Vec<_>>().into_iter(),
            ))
        } else {
            Source::Trace(Box::new(std::iter::once(String::new())))
        };
        Self {
            source,
            record: None,
            record_path: None,
            model: false,
            next: None,
            visited: Vec::new(),
            program_id: None,
        }
    }

    /// A fresh deterministic stream, independent of the process environment.
    pub fn from_seed(seed: u64) -> Self {
        Self::from_reader(Replay::new(seed))
    }

    pub fn from_reader(reader: impl Read + 'a) -> Self {
        Self {
            source: Source::Entropy(Box::new(reader)),
            record: None,
            record_path: None,
            model: false,
            next: None,
            visited: Vec::new(),
            program_id: None,
        }
    }

    /// Pull one zero-based rank per executed draw. Skipped paths and
    /// failures leave the remaining iterator untouched.
    pub fn from_ranks<I: IntoIterator<Item = BigInt>>(ranks: I) -> Self
    where
        I::IntoIter: 'a,
    {
        Self {
            source: Source::Ranks(Box::new(ranks.into_iter().fuse().map(Some))),
            record: None,
            record_path: None,
            model: false,
            next: None,
            visited: Vec::new(),
            program_id: None,
        }
    }

    fn parse_ranks(input: &[u8]) -> Self {
        let input = input.to_owned();
        let mut next = (!input.is_empty()).then_some(0);
        let ranks = std::iter::from_fn(move || {
            let start = next.take()?;
            let field = &input[start..];
            let field = if let Some(i) = field.iter().position(|&b| b == b',') {
                next = Some(start + i + 1);
                &field[..i]
            } else {
                field
            };
            Some(
                if !field.is_empty() && field.iter().all(u8::is_ascii_digit) {
                    BigInt::parse_bytes(field, 10)
                } else {
                    None
                },
            )
        });
        Self {
            source: Source::Ranks(Box::new(ranks)),
            record: None,
            record_path: None,
            model: false,
            next: None,
            visited: Vec::new(),
            program_id: None,
        }
    }

    pub fn for_model(ranks: Vec<BigInt>) -> Choices<'static> {
        let mut choices = Choices::from_ranks(ranks);
        choices.model = true;
        choices
    }

    pub fn model_next(&self) -> Option<&Population> {
        self.next.as_ref()
    }

    pub fn model_visited(&self) -> &[(Population, BigInt)] {
        &self.visited
    }

    pub fn bind_program(&mut self, id: u64) -> Result<(), &'static str> {
        if let Some(previous) = self.program_id {
            return if previous == id {
                Ok(())
            } else {
                Err("InvalidRank")
            };
        }
        if let Source::Trace(lines) = &mut self.source {
            if lines.next().as_deref() != Some(format!("program:{id:016x}").as_str()) {
                return Err("InvalidRank");
            }
        }
        if let Some(path) = self.record_path.take() {
            self.record = Some(Box::new(
                std::fs::File::create(path).map_err(|_| "ChoiceUnavailable")?,
            ));
        }
        if let Some(record) = &mut self.record {
            write!(record, "KAKOI-TRACE-2\nprogram:{id:016x}\n")
                .map_err(|_| "ChoiceUnavailable")?;
        }
        self.program_id = Some(id);
        Ok(())
    }

    pub fn has_program(&self) -> bool {
        self.program_id.is_some()
    }

    pub fn draw(&mut self, population: &Population) -> Result<Value, &'static str> {
        if (matches!(self.source, Source::Trace(_))
            || self.record.is_some()
            || self.record_path.is_some())
            && self.program_id.is_none()
        {
            return Err("InvalidRank");
        }
        let size = match population {
            Population::Bool => BigInt::from(2),
            Population::Int(set) => set
                .cardinality()
                .filter(|n| *n > BigInt::ZERO)
                .ok_or("InvalidDomain")?,
        };
        let rank = match &mut self.source {
            Source::TraceError => return Err("InvalidRank"),
            Source::Entropy(reader) => random_rank(reader, &size)?,
            Source::Ranks(ranks) => match ranks.next() {
                Some(Some(rank)) => rank,
                Some(None) => return Err("InvalidRank"),
                None => {
                    if self.model {
                        self.next = Some(population.clone());
                    }
                    return Err("ChoiceExhausted");
                }
            },
            Source::Trace(lines) => {
                let line = lines.next().ok_or("ChoiceExhausted")?;
                let (kind, rank) = line.split_once(':').ok_or("InvalidRank")?;
                let encoded = population.encode();
                let expected = hex(&encoded);
                if kind != expected || rank.is_empty() || !rank.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err("InvalidRank");
                }
                BigInt::parse_bytes(rank.as_bytes(), 10).ok_or("InvalidRank")?
            }
        };
        if rank < BigInt::ZERO || rank >= size {
            return Err("InvalidRank");
        }
        if self.model {
            self.visited.push((population.clone(), rank.clone()));
        }
        if let Some(record) = &mut self.record {
            let kind = hex(&population.encode());
            writeln!(record, "{kind}:{rank}").map_err(|_| "ChoiceUnavailable")?;
        }
        match population {
            Population::Bool => Ok(Value::Bool(rank != BigInt::ZERO)),
            Population::Int(set) => set.select(&rank).map(Value::Int).map_err(|_| "InvalidRank"),
        }
    }

    pub fn finish(&mut self) -> Result<(), &'static str> {
        if matches!(self.source, Source::TraceError) {
            return Err("InvalidRank");
        }
        if let Source::Trace(lines) = &mut self.source {
            if lines.next().is_some() {
                return Err("InvalidRank");
            }
        }
        if let Some(record) = &mut self.record {
            record.flush().map_err(|_| "ChoiceUnavailable")?;
        }
        Ok(())
    }
}

fn random_rank(reader: &mut dyn Read, size: &BigInt) -> Result<BigInt, &'static str> {
    // Mask to the bit width of the last rank. Every candidate then has
    // equally many byte preimages. Rejecting the unused tail leaves exactly
    // one candidate per value and accepts more than half of all attempts.
    let bits = (size - 1u8).bits();
    if bits == 0 {
        return Ok(BigInt::ZERO);
    }
    let len = usize::try_from(bits.div_ceil(8)).map_err(|_| "ChoiceUnavailable")?;
    let mut bytes = vec![0; len];
    let mask = u8::MAX >> ((8 - bits % 8) % 8);
    loop {
        reader
            .read_exact(&mut bytes)
            .map_err(|_| "ChoiceUnavailable")?;
        bytes[0] &= mask;
        let candidate = BigInt::from_bytes_be(Sign::Plus, &bytes);
        if candidate < *size {
            return Ok(candidate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, io::Cursor};

    #[test]
    fn replay_bytes_cross_word_boundaries_without_padding() {
        let mut stream = Replay::new(0);
        let mut bytes = [0; 24];
        for part in bytes.chunks_mut(5) {
            stream.read_exact(part).unwrap();
        }
        assert_eq!(
            bytes,
            [
                0xaf, 0xcd, 0x1d, 0x7b, 0x39, 0xa8, 0x20, 0xe2, 0xf4, 0x65, 0xb9, 0xa1, 0x6a, 0x9e,
                0x78, 0x6e, 0x4f, 0x45, 0x09, 0x80, 0x18, 0x5d, 0xc4, 0x06,
            ]
        );
        let mut whole = [0; 24];
        Replay::new(0).read_exact(&mut whole).unwrap();
        assert_eq!(bytes, whole);
    }

    #[test]
    fn seeded_streams_are_local_and_use_the_normal_rejection_sampler() {
        let mut first = Choices::from_seed(0);
        let mut second = Choices::from_seed(0);
        for stream in [&mut first, &mut second] {
            assert_eq!(stream.draw(&ints(&[(9, 9)])), Ok(Value::Int(9.into())));
            // 0xaf masks to 7 and retries. 0xcd masks to 5.
            assert_eq!(stream.draw(&ints(&[(1, 6)])), Ok(Value::Int(6.into())));
            assert_eq!(stream.draw(&ints(&[(0, 255)])), Ok(Value::Int(0x1d.into())));
        }
        let mut max = Choices::from_seed(u64::MAX);
        assert_eq!(max.draw(&ints(&[(0, 255)])), Ok(Value::Int(0x20.into())));
    }

    fn ints(runs: &[(i32, i32)]) -> Population {
        Population::Int(Arc::new(IntegerSet::from_intervals(
            runs.iter()
                .map(|&(lo, hi)| (lo.into(), hi.into()))
                .collect(),
        )))
    }

    #[test]
    fn each_rank_matches_independently_enumerated_distinct_values() {
        // Exhaust all pairs, including overlaps, duplicates, gaps, reversed
        // endpoints and negative values. Enumeration is only used by the oracle.
        let intervals = || (-3..=3).flat_map(|a| (-3..=3).map(move |b| (a, b)));
        for a in intervals() {
            for b in intervals() {
                let runs = [a, b];
                let values: BTreeSet<_> = runs.iter().flat_map(|&(lo, hi)| lo..=hi).collect();
                let population = ints(&runs);
                assert_eq!(population.valid(), !values.is_empty());
                if values.is_empty() {
                    continue;
                }
                let mut choices = Choices::from_ranks((0..=values.len()).map(BigInt::from));
                for v in values {
                    assert_eq!(
                        choices.draw(&population),
                        Ok(Value::Int(v.into())),
                        "{runs:?}"
                    );
                }
                assert_eq!(choices.draw(&population), Err("InvalidRank"));
            }
        }
    }

    #[test]
    fn each_accepted_rank_has_equally_many_byte_preimages() {
        for size in [2usize, 3, 5, 6, 127, 128, 129, 255, 256] {
            let mut counts = vec![0; size];
            let mut rejected = 0;
            for byte in 0..=255u8 {
                match random_rank(&mut &[byte][..], &size.into()) {
                    Ok(rank) => counts[usize::try_from(rank).unwrap()] += 1,
                    Err("ChoiceUnavailable") => rejected += 1, // retry hit EOF
                    Err(code) => panic!("{code}"),
                }
            }
            let copies = 256 / size.next_power_of_two();
            assert_eq!(counts, vec![copies; size]);
            assert_eq!(rejected, 256 - copies * size);
        }
    }

    #[test]
    fn retries_consume_fresh_bytes_and_preserve_the_suffix() {
        let mut choices = Choices::from_reader(Cursor::new([7, 6, 0xfd, 0, 1]));
        assert_eq!(choices.draw(&ints(&[(1, 6)])), Ok(Value::Int(6.into())));
        assert_eq!(choices.draw(&Population::Bool), Ok(Value::Bool(false)));
        assert_eq!(choices.draw(&Population::Bool), Ok(Value::Bool(true)));
        assert_eq!(choices.draw(&Population::Bool), Err("ChoiceUnavailable"));
        let mut short = Choices::from_reader(Cursor::new([0]));
        assert_eq!(short.draw(&ints(&[(0, 256)])), Err("ChoiceUnavailable"));
    }

    #[test]
    fn ranks_and_retries_beyond_machine_width() {
        let high = BigInt::from(1) << 128usize;
        let population = Population::Int(Arc::new(IntegerSet::from_intervals(vec![
            (-&high, (-1).into()),
            (7.into(), 7.into()),
        ])));
        let mut choices = Choices::parse_ranks(format!("0,{},{}", &high - 1u8, high).as_bytes());
        assert_eq!(choices.draw(&population), Ok(Value::Int(-&high)));
        assert_eq!(choices.draw(&population), Ok(Value::Int((-1).into())));
        assert_eq!(choices.draw(&population), Ok(Value::Int(7.into())));

        // The first candidate equals the size. The second is the last rank.
        let mut bytes = (&high + 1u8).to_bytes_be().1;
        bytes.extend(high.to_bytes_be().1);
        let mut random = Choices::from_reader(Cursor::new(bytes));
        assert_eq!(random.draw(&population), Ok(Value::Int(7.into())));
        assert_eq!(random.draw(&population), Err("ChoiceUnavailable"));
        let encoded = population.encode();
        assert!(encoded.len() < 100);
        assert_eq!(Population::decode(&encoded), Ok(population));
    }

    #[test]
    fn invalid_domains_spend_nothing_and_singletons_take_only_test_ranks() {
        let singleton = ints(&[(42, 42)]);
        let mut test = Choices::from_ranks([0.into(), 1.into()]);
        let mut random = Choices::from_reader(io::empty());
        for invalid in [ints(&[]), Population::Int(Arc::new(IntegerSet::all()))] {
            assert!(!invalid.valid());
            assert!(Population::decode(&invalid.encode()).is_err());
            assert_eq!(test.draw(&invalid), Err("InvalidDomain"));
            assert_eq!(random.draw(&invalid), Err("InvalidDomain"));
        }
        for source in [&mut test, &mut random] {
            assert_eq!(source.draw(&singleton), Ok(Value::Int(42.into())));
        }
        assert_eq!(test.draw(&Population::Bool), Ok(Value::Bool(true)));
        assert_eq!(test.draw(&singleton), Err("ChoiceExhausted"));
    }

    #[test]
    fn malformed_or_exhausted_streams_never_switch_to_entropy() {
        let b = &Population::Bool;
        assert_eq!(Choices::parse_ranks(b"").draw(b), Err("ChoiceExhausted"));
        assert_eq!(
            Choices::from_ranks([(-1).into()]).draw(b),
            Err("InvalidRank")
        );
        for bad in ["-0", "+1", "1_0", " 1", "0 ", "０", "2", "", ",1"] {
            let mut choices = Choices::parse_ranks(format!("00,{bad}").as_bytes());
            assert_eq!(choices.draw(b), Ok(Value::Bool(false)));
            assert_eq!(choices.draw(b), Err("InvalidRank"), "{bad:?}");
        }
        assert_eq!(Choices::parse_ranks(&[0xff]).draw(b), Err("InvalidRank"));
    }

    #[test]
    fn versioned_trace_checks_population_order_and_unconsumed_entries() {
        let input = format!(
            "KAKOI-TRACE-2\nprogram:000000000000002a\n{}:1\n{}:0\n",
            hex(&Population::Bool.encode()),
            hex(&ints(&[(4, 5)]).encode())
        );
        let mut stream = Choices::from_trace(input.clone());
        assert_eq!(stream.bind_program(42), Ok(()));
        assert_eq!(stream.draw(&Population::Bool), Ok(Value::Bool(true)));
        assert_eq!(stream.draw(&ints(&[(4, 5)])), Ok(Value::Int(4.into())));
        assert_eq!(stream.finish(), Ok(()));
        let mut extra = Choices::from_trace(input);
        assert_eq!(extra.bind_program(42), Ok(()));
        assert_eq!(extra.draw(&Population::Bool), Ok(Value::Bool(true)));
        assert_eq!(extra.finish(), Err("InvalidRank"));
        for malformed in [
            "",
            "KAKOI-TRACE-1\n42:0\n",
            "KAKOI-TRACE-2\nprogram:000000000000002a\n42:x\n",
            "KAKOI-TRACE-2\nprogram:000000000000002a\n42:2\n",
        ] {
            let mut stream = Choices::from_trace(malformed.to_owned());
            let _ = stream.bind_program(42);
            assert_eq!(stream.draw(&Population::Bool), Err("InvalidRank"));
        }
        let mut wrong =
            Choices::from_trace("KAKOI-TRACE-2\nprogram:000000000000002a\n42:0\n".to_owned());
        assert_eq!(wrong.bind_program(42), Ok(()));
        assert_eq!(wrong.draw(&ints(&[(0, 1)])), Err("InvalidRank"));
        let mut empty = Choices::from_trace("KAKOI-TRACE-2\nprogram:000000000000002a\n".into());
        assert_eq!(empty.bind_program(42), Ok(()));
        assert_eq!(empty.draw(&Population::Bool), Err("ChoiceExhausted"));
    }

    #[test]
    fn serialized_runs_must_be_complete_and_normalized() {
        for population in [
            Population::Bool,
            ints(&[(0, 0), (-129, -128), (127, 128), (128, 255)]),
        ] {
            let bytes = population.encode();
            assert_eq!(Population::decode(&bytes), Ok(population));
            for end in 0..bytes.len() {
                assert!(Population::decode(&bytes[..end]).is_err());
            }
        }
        for bad in [
            b".".as_slice(),
            b"BB",
            b"I\xff\xff\xff\xff\xff\xff\xff\xff.",
            b"X.",
        ] {
            assert!(Population::decode(bad).is_err());
        }
        let mut pair = ints(&[(0, 1)]).encode();
        let mut reversed = pair.clone();
        reversed[9] = 2;
        assert!(Population::decode(&reversed).is_err());
        let mut padded = pair.clone();
        padded[1] = 2;
        padded.insert(9, 0);
        assert!(Population::decode(&padded).is_err());
        pair.pop();
        for second in [(0, 1), (1, 3), (2, 4), (-5, -3)] {
            let bytes = [pair.clone(), ints(&[second]).encode()].concat();
            assert!(Population::decode(&bytes).is_err());
        }
    }
}
