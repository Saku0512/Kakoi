use kakoi_core::{
    BigInt,
    integer_set::{IntegerSet, RankError},
    ir::Value,
    sampling::{Choices, Population},
};
use std::sync::Arc;

#[test]
fn cached_ranks_match_enumeration_and_do_not_change_set_identity() {
    let set = IntegerSet::from_intervals(vec![
        ((-10).into(), (-8).into()),
        (2.into(), 3.into()),
        (20.into(), 20.into()),
    ]);
    let untouched = set.clone();
    assert_eq!(set.cardinality(), Some(6.into()));
    assert_eq!(set.cardinality(), Some(6.into()));
    assert_eq!(set, untouched);
    for (rank, expected) in [-10, -9, -8, 2, 3, 20].into_iter().enumerate() {
        assert_eq!(set.select(&BigInt::from(rank)), Ok(BigInt::from(expected)));
    }
    assert_eq!(set.select(&6.into()), Err(RankError::OutOfRange));
    assert_eq!(set.select(&(-1).into()), Err(RankError::OutOfRange));
    assert_eq!(set, untouched);
    assert_eq!(set.cmp(&untouched), std::cmp::Ordering::Equal);
    assert_eq!(set.cardinality(), Some(6.into()));
    assert_eq!(IntegerSet::default().cardinality(), Some(0.into()));
    assert_eq!(
        IntegerSet::from_intervals(vec![(4.into(), 9.into())]).cardinality(),
        Some(6.into())
    );
    assert_eq!(IntegerSet::all().cardinality(), None);
    assert_eq!(
        IntegerSet::all().select(&0.into()),
        Err(RankError::Infinite)
    );
}

#[test]
fn draws_share_the_cached_size_and_preserve_rank_errors() {
    let set = IntegerSet::from_intervals(vec![((-3).into(), (-2).into()), (5.into(), 5.into())]);
    let population = Population::Int(Arc::new(set));
    let mut choices = Choices::from_ranks([0.into(), 1.into(), 2.into(), 3.into()]);
    for expected in [-3, -2, 5] {
        assert_eq!(choices.draw(&population), Ok(Value::Int(expected.into())));
    }
    assert_eq!(choices.draw(&population), Err("InvalidRank"));
    assert_eq!(choices.draw(&population), Err("ChoiceExhausted"));
}
