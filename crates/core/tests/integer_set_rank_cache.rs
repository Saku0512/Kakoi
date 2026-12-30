use kakoi_core::{
    BigInt,
    integer_set::{IntegerSet, RankError},
};

#[test]
fn cached_ranks_match_enumeration_and_do_not_change_set_identity() {
    let set = IntegerSet::from_intervals(vec![
        ((-10).into(), (-8).into()),
        (2.into(), 3.into()),
        (20.into(), 20.into()),
    ]);
    let untouched = set.clone();
    for (rank, expected) in [-10, -9, -8, 2, 3, 20].into_iter().enumerate() {
        assert_eq!(set.select(&BigInt::from(rank)), Ok(BigInt::from(expected)));
    }
    assert_eq!(set.select(&6.into()), Err(RankError::OutOfRange));
    assert_eq!(set.select(&(-1).into()), Err(RankError::OutOfRange));
    assert_eq!(set, untouched);
    assert_eq!(set.cmp(&untouched), std::cmp::Ordering::Equal);
    assert_eq!(
        IntegerSet::all().select(&0.into()),
        Err(RankError::Infinite)
    );
}
