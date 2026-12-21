(* Binary64 on an integer scale with one unit equal to 2^-1074. *)
From Coq Require Import Bool ZArith Lia Floats.SpecFloat.
Open Scope Z_scope.
(* Exact scaled integer rounding. No host floating-point operations. *)
Definition nearest n d :=
  let q := n / d in let r := n mod d in
  if 2*r <? d then q
  else if (2*r =? d) && Z.even q then q else Z.succ q.
Theorem nearest_even n d : 0 < d ->
  let q := nearest n d in
  2 * Z.abs (n - d*q) <= d /\
  (2 * Z.abs (n - d*q) = d -> Z.even q = true).
Proof.
  intros D. pose proof (Z.div_mod n d ltac:(lia)) as E.
  pose proof (Z.mod_pos_bound n d D) as B.
  cbv zeta. unfold nearest.
  destruct (2*(n mod d) <? d) eqn:L.
  - apply Z.ltb_lt in L. rewrite Z.abs_eq by lia. lia.
  - apply Z.ltb_ge in L. destruct (_ && _) eqn:T.
    + rewrite andb_true_iff,Z.eqb_eq in T. rewrite Z.abs_eq by lia. split; [lia|tauto].
    + rewrite andb_false_iff,Z.eqb_neq in T. rewrite Z.mul_succ_r,Z.abs_neq by lia.
      split; [lia|]. intro H. rewrite Z.even_succ.
      assert (F : Z.even (n/d) = false) by (destruct T; [lia|auto]).
      rewrite <- Z.negb_odd in F. now apply negb_false_iff in F.
Qed.
Theorem minimum_error n d k : 0 < d ->
  Z.abs (n - d * nearest n d) <= Z.abs (n-d*k).
Proof.
  intro D. destruct (nearest_even n d D) as [B _]. cbn zeta in B.
  destruct (Z.compare_spec k (nearest n d)); [now subst k| |];
    destruct (Z.abs_spec (n-d*nearest n d));
    destruct (Z.abs_spec (n-d*k)); nia.
Qed.

(* Scale in units of the smallest binary64 subnormal. An overflow or an
   invalid encoding cannot enter the scalar literal language. *)
Definition shiftFor n d := Z.max 0 (Z.log2 (n/d) - 52).
Definition pack sign m shift :=
  if m =? 0 then S754_zero sign else
  if m =? 2^53 then S754_finite sign (Z.to_pos (2^52)) (shift-1073)
  else S754_finite sign (Z.to_pos m) (shift-1074).
Definition grid m s :=
  0 <= s /\ 0 <= m < 2^53 /\ (s = 0 \/ 2^52 <= m).
Definition mant n d := nearest n (d * 2^shiftFor n d).
Lemma scale_bounds n d : 0 <= n -> 0 < d ->
  let s := shiftFor n d in
  0 <= s /\ n < d * 2^s * 2^53 /\ (s = 0 \/ d * 2^s * 2^52 <= n).
Proof.
  intros N D s. unfold shiftFor in s.
  assert (S : 0 <= s) by (unfold s; lia).
  split; [exact S|].
  pose proof (Z.div_mod n d ltac:(lia)).
  pose proof (Z.mod_pos_bound n d D).
  destruct (Z.eq_dec (n/d) 0) as [Z|Z].
  - unfold s. rewrite Z. change (Z.max 0 (Z.log2 0 - 52)) with 0.
    split; [lia|auto].
  - pose proof (Z.log2_spec (n/d) ltac:(nia)) as [A B].
    split.
    + assert (L : Z.succ (Z.log2 (n/d)) <= s + 53) by (unfold s; lia).
      pose proof (Z.pow_le_mono_r 2 _ _ ltac:(lia) L) as U.
      rewrite Z.pow_add_r in U by lia.
      assert (n/d + 1 <= 2^s * 2^53) by lia. nia.
    + destruct (Z.eq_dec s 0); [auto|]. right.
      replace (Z.log2 (n/d)) with (s+52) in A by (unfold s;lia).
      rewrite Z.pow_add_r in A by lia. nia.
Qed.
Lemma rounding_bounds n d : 0 <= n -> 0 < d ->
  0 <= shiftFor n d /\ 0 <= mant n d <= 2^53 /\
  (shiftFor n d = 0 \/ 2^52 <= mant n d).
Proof.
  intros N D. destruct (scale_bounds n d N D) as [S [U L]].
  assert (P : 0 < 2^shiftFor n d) by (apply Z.pow_pos_nonneg; lia).
  pose proof (Z.mul_pos_pos _ _ D P) as F.
  destruct (nearest_even n _ F) as [B _]. unfold mant.
  destruct (Z.abs_spec (n - d * 2^shiftFor n d * nearest n (d * 2^shiftFor n d))); nia.
Qed.
Definition rounded n d := (2^shiftFor n d) * mant n d.
Theorem global_nearest n d m e : 0 <= n -> 0 < d -> grid m e ->
  Z.abs (n - d * rounded n d) <= Z.abs (n - d * (2^e * m)).
Proof.
  intros N D [E [[M U] _]].
  destruct (scale_bounds n d N D) as [S [_ L]].
  assert (P : 0 < d * 2^shiftFor n d)
    by (apply Z.mul_pos_pos; [assumption|apply Z.pow_pos_nonneg; lia]).
  unfold rounded,mant. rewrite Z.mul_assoc.
  destruct (Z_le_gt_dec (shiftFor n d) e) as [H|H].
  - replace e with (shiftFor n d + (e-shiftFor n d)) by lia.
    rewrite Z.pow_add_r by lia. rewrite <- (Z.mul_assoc (2^shiftFor n d)).
    rewrite Z.mul_assoc. apply minimum_error; exact P.
  - eapply Z.le_trans; [apply (minimum_error _ _ (2^52) P)|].
    destruct L; [lia|].
    assert (B : 2^(e+1) <= 2^shiftFor n d) by (apply Z.pow_le_mono_r; lia).
    rewrite Z.pow_add_r in B by lia.
    assert (C : 0 < 2^e) by (apply Z.pow_pos_nonneg;lia).
    assert (F : 2^e * m < 2^shiftFor n d * 2^52) by nia.
    rewrite Z.abs_eq by lia. rewrite Z.abs_eq by nia. nia.
Qed.
Lemma digit_log m : Z.pos (digits2_pos m) = Z.log2 (Z.pos m) + 1.
Proof.
  induction m; [| |reflexivity].
  - change (Z.pos (Pos.succ (digits2_pos m)) = Z.log2 (2 * Z.pos m + 1) + 1).
    rewrite Z.log2_succ_double by lia. lia.
  - change (Z.pos (Pos.succ (digits2_pos m)) = Z.log2 (2 * Z.pos m) + 1).
    rewrite Z.log2_double by lia. lia.
Qed.
Lemma encoding_iff sign m s :
  valid_binary 53 1024 (S754_finite sign m (s-1074)) = true <->
  grid (Z.pos m) s /\ s <= 2045.
Proof.
  unfold valid_binary,bounded,canonical_mantissa,fexp,emin,grid.
  rewrite digit_log,andb_true_iff,Z.leb_le.
  unfold Zeq_bool. match goal with |- context [Z.compare ?x ?y] => destruct (Z.compare_spec x y) end;
    pose proof (Z.log2_lt_pow2 (Z.pos m) 53 ltac:(lia));
    pose proof (Z.log2_le_pow2 (Z.pos m) 52 ltac:(lia)); 
    split; intros; try discriminate; try reflexivity; lia.
Qed.
Definition units f :=
  match f with
  | S754_finite _ m e => 2^(e+1074) * Z.pos m
  | _ => 0 end.
Definition infinity f :=
  match f with S754_infinity _ => true | _ => false end.
Definition round64 sign n d :=
  let f := pack sign (mant n d) (shiftFor n d) in
  if valid_binary 53 1024 f then f else S754_infinity sign.
Lemma round_valid sign n d : valid_binary 53 1024 (round64 sign n d) = true.
Proof.
  unfold round64. cbv zeta. destruct (valid_binary _ _ (pack _ _ _)) eqn:E; [exact E|reflexivity].
Qed.
Lemma packed sign m s :
  0 <= s -> 0 <= m <= 2^53 -> (s = 0 \/ 2^52 <= m) ->
  units (pack sign m s) = 2^s * m /\
  (valid_binary 53 1024 (pack sign m s) = true <-> 2^s * m < 2^2098).
Proof.
  intros S M L.
  assert (B : forall k i, 0 <= i -> 2^52 <= k < 2^53 ->
       (i <= 2045 <-> 2^i * k < 2^2098)).
  { intros k i I K. split; intro H.
    - pose proof (Z.pow_le_mono_r 2 i 2045 ltac:(lia) H) as A.
      assert (P : 0 < 2^i) by (apply Z.pow_pos_nonneg; lia).
      replace (2^2098) with (2^2045 * 2^53) by reflexivity. nia.
    - destruct (Z_le_gt_dec i 2045); [assumption|].
      pose proof (Z.pow_le_mono_r 2 2046 i ltac:(lia) ltac:(lia)).
      replace (2^2098) with (2^2046 * 2^52) in H by reflexivity. nia. }
  unfold pack. destruct (m =? 0) eqn:Z.
  - apply Z.eqb_eq in Z. subst m. rewrite Z.mul_0_r. split; [reflexivity|].
    split; [intros; apply Z.pow_pos_nonneg;lia|reflexivity].
  - apply Z.eqb_neq in Z. destruct (m =? 2^53) eqn:C.
    + apply Z.eqb_eq in C. subst m.
      replace (s-1073) with (s+1-1074) by lia.
      rewrite encoding_iff. change (Z.pos (Z.to_pos (2^52))) with (2^52).
      replace (2^s * 2^53) with (2^(s+1)*2^52)
        by (rewrite Z.pow_add_r by lia; ring).
      split.
      * unfold units. replace (s+1-1074+1074) with (s+1) by lia. reflexivity.
      * rewrite <- B by lia. unfold grid. lia.
    + apply Z.eqb_neq in C.
      rewrite encoding_iff,Z2Pos.id by lia. split.
      * unfold units. rewrite Z2Pos.id by lia. replace (s-1074+1074) with s by lia. reflexivity.
      * destruct L as [->|L].
        -- change (2^0) with 1. unfold grid. lia.
        -- rewrite <- B by lia. unfold grid. lia.
Qed.
Theorem round_spec sign n d : 0 <= n -> 0 < d ->
  let f := round64 sign n d in
  (infinity f = true <-> 2^2098 <= rounded n d) /\
  (infinity f = false ->
    units f = rounded n d /\
    (forall m e, grid m e -> Z.abs (n-d*units f) <= Z.abs (n-d*(2^e*m))) /\
    (2 * Z.abs (n-d*units f) = d * 2^shiftFor n d -> Z.even (mant n d) = true)).
Proof.
  intros N D. destruct (rounding_bounds n d N D) as [S [M L]].
  destruct (packed sign _ _ S M L) as [U V].
  unfold round64. cbv zeta. destruct (valid_binary _ _ _) eqn:F.
  - assert (I : infinity (pack sign (mant n d) (shiftFor n d)) = false).
    { unfold pack. destruct (_ =? _); [reflexivity|destruct (_ =? _);reflexivity]. }
    rewrite I. split.
    + unfold rounded. split; [discriminate|lia].
    + intros _. split; [exact U|]. rewrite U.
      split; [intros;apply global_nearest;auto|].
      unfold mant. rewrite Z.mul_assoc.
      apply (proj2 (nearest_even _ _ (Z.mul_pos_pos _ _ D (Z.pow_pos_nonneg 2 _ ltac:(lia) S)))).
  - unfold rounded. split; [split; [intros;lia|reflexivity]|discriminate].
Qed.

(* Signed finite addition uses the common exact scale. Exact cancellation
   gives positive zero except when both operands are negative zeros. *)
Definition negative f := match f with
  | S754_zero b | S754_infinity b | S754_finite b _ _ => b | S754_nan => false end.
Definition signed f := if negative f then - units f else units f.
Definition add64 a b :=
  match a,b with
  | S754_nan,_ | _,S754_nan => S754_nan
  | S754_infinity x,S754_infinity y => if xorb x y then S754_nan else a
  | S754_infinity _,_ => a | _,S754_infinity _ => b
  | _,_ =>
    let z := signed a + signed b in
    round64 (if z =? 0 then negative a && negative b else z <? 0) (Z.abs z) 1 end.
Definition mul64 a b :=
  let sign := xorb (negative a) (negative b) in
  match a,b with
  | S754_nan,_ | _,S754_nan
  | S754_infinity _,S754_zero _ | S754_zero _,S754_infinity _ => S754_nan
  | S754_infinity _,_ | _,S754_infinity _ => S754_infinity sign
  | _,_ => round64 sign (units a * units b) (2^1074) end.
Definition div64 a b :=
  let sign := xorb (negative a) (negative b) in
  match a,b with
  | S754_nan,_ | _,S754_nan
  | S754_infinity _,S754_infinity _ | S754_zero _,S754_zero _ => S754_nan
  | S754_infinity _,_ | _,S754_zero _ => S754_infinity sign
  | _,S754_infinity _ => S754_zero sign
  | _,_ => round64 sign (units a * 2^1074) (units b) end.
Lemma add_valid a b : valid_binary 53 1024 (add64 a b) = true.
Proof.
  destruct a,b; cbn [add64]; try apply round_valid; try reflexivity.
  destruct (xorb _ _); reflexivity.
Qed.
Lemma mul_valid a b : valid_binary 53 1024 (mul64 a b) = true.
Proof. destruct a,b; cbn [mul64]; try apply round_valid; reflexivity. Qed.
Lemma div_valid a b : valid_binary 53 1024 (div64 a b) = true.
Proof. destruct a,b; cbn [div64]; try apply round_valid; reflexivity. Qed.
Lemma opp_valid a : valid_binary 53 1024 a = true -> valid_binary 53 1024 (SFopp a) = true.
Proof. destruct a; auto. Qed.
