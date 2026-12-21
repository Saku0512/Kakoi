(* The rounding cell of a positive magnitude has no holes, even when
   its two sides differ in width. This justifies testing two adjacent
   points instead of enumerating every coefficient at an exponent. *)
From Coq Require Import ZArith Bool Lia Floats.SpecFloat.
Require Import Binary64 Formatting.
Open Scope Z_scope.

Lemma rounded_grid n d : 0 <= n -> 0 < d ->
  exists m e, grid m e /\ rounded n d = 2^e*m.
Proof.
  intros N D. destruct (rounding_bounds n d N D) as [S [B L]].
  unfold rounded. destruct (Z.eq_dec (mant n d) (2^53)) as [E|E].
  - exists (2^52),(shiftFor n d + 1). split;[unfold grid;lia|].
    rewrite E,Z.pow_add_r by lia. rewrite <- Z.mul_assoc. reflexivity.
  - exists (mant n d),(shiftFor n d). split;[unfold grid;lia|reflexivity].
Qed.
Lemma compares_rounded n m d : 0 <= n -> 0 <= m -> 0 < d ->
  Z.abs (n-d*rounded n d) <= Z.abs (n-d*rounded m d).
Proof.
  intros N M D. destruct (rounded_grid m d M D) as [v [e [V R]]].
  rewrite R. now apply global_nearest.
Qed.
Lemma nearest_inside a b x y :
  (a <= b <= x \/ x <= b <= a) ->
  Z.abs (a-x) <= Z.abs (a-y) -> Z.abs (b-y) <= Z.abs (b-x) ->
  a <> b -> x = y.
Proof. intros. zify. lia. Qed.
Lemma rounded_inside a b d : 0 <= a -> 0 <= b -> 0 < d ->
  (a <= b <= d * rounded a d \/ d * rounded a d <= b <= a) ->
  rounded b d = rounded a d.
Proof.
  intros A B D I. destruct (Z.eq_dec a b) as [->|N];[reflexivity|].
  pose proof (nearest_inside _ _ _ _ I (compares_rounded _ _ _ A B D)
                                      (compares_rounded _ _ _ B A D) N). nia.
Qed.
Lemma finite_positive f : 0 < units f -> infinity f = false.
Proof. destruct f;cbn [units infinity];intros;try lia;reflexivity. Qed.
Lemma cell_closed a b d x : 0 <= a -> 0 <= b -> 0 < d -> 0 < x ->
  units (round64 false a d) = x -> (a <= b <= d*x \/ d*x <= b <= a) ->
  units (round64 false b d) = x.
Proof.
  intros A B D X R H.
  destruct (round_spec false a d A D) as [U F].
  destruct (round_spec false b d B D) as [V G].
  assert (I: infinity (round64 false a d) = false) by (apply finite_positive;lia).
  specialize (F I). assert (Z : rounded a d = x) by lia.
  assert (Y : rounded b d = rounded a d) by (apply rounded_inside;try assumption;now rewrite Z).
  assert (J: infinity (round64 false b d) = false).
  { apply not_true_iff_false. rewrite V,Y,<-U. congruence. }
  rewrite (proj1 (G J)),Y,Z. reflexivity.
Qed.

Definition decimalStep e := unitScale * 10^(Z.max e 0).
Definition decimalFactor e := 10^(Z.max (-e) 0).
Lemma factor_pos e : 0 < decimalFactor e.
Proof. unfold decimalFactor. apply Z.pow_pos_nonneg;lia. Qed.
Lemma step_pos e : 0 < decimalStep e.
Proof. unfold decimalStep,unitScale. apply Z.mul_pos_pos;apply Z.pow_pos_nonneg;lia. Qed.
Lemma trip_spec x e m : roundTrips x m e = true <->
  0 < m /\ units (round64 false (m * decimalStep e) (decimalFactor e)) = x.
Proof.
  unfold roundTrips,decimalStep,decimalFactor.
  rewrite andb_true_iff,Z.ltb_lt,Z.eqb_eq,Z.mul_comm with (n:=unitScale),Z.mul_assoc.
  reflexivity.
Qed.
Lemma adjacent x e m : 0 < x -> roundTrips x m e = true ->
  let q := x*decimalFactor e / decimalStep e in
  (m <= q -> roundTrips x q e = true) /\ (q < m -> roundTrips x (q+1) e = true).
Proof.
  intro X. rewrite trip_spec. intros [M E] q.
  pose proof (factor_pos e). pose proof (step_pos e).
  pose proof (Z.div_mod (x*decimalFactor e) (decimalStep e) ltac:(lia)).
  pose proof (Z.mod_pos_bound (x*decimalFactor e) (decimalStep e) ltac:(lia)).
  assert (Q : 0 <= q) by (unfold q;apply Z.div_pos;nia).
  fold q in H1. split;intro B;apply trip_spec;split;try lia.
  all: eapply cell_closed;[| | | |exact E|];nia.
Qed.

Lemma neighbours n d : 0 < d ->
  nearest n d = n/d \/ nearest n d = n/d+1.
Proof.
  intros. unfold nearest. destruct (_ <? _);[auto|]. destruct (andb _ _);unfold Z.succ;auto.
Qed.
Lemma candidate_pair x e :
  let q := x * decimalFactor e / decimalStep e in
  let a := nearest (x * decimalFactor e) (decimalStep e) in
  candidate x e =
    if roundTrips x a e then Some a else
    if a =? q then
      if roundTrips x (q+1) e then Some (q+1) else None
    else if roundTrips x q e then Some q else None.
Proof.
  intros q a. unfold candidate. fold (decimalFactor e) (decimalStep e) a q.
  destruct (roundTrips x a e);[reflexivity|].
  destruct (a =? q) eqn:E.
  - apply Z.eqb_eq in E. now rewrite E.
  - apply Z.eqb_neq in E.
    pose proof (neighbours (x * decimalFactor e) _ (step_pos e)) as P. fold q a in P.
    replace (a-1) with q by lia. reflexivity.
Qed.
Theorem candidate_complete x e m : 0 < x -> roundTrips x m e = true ->
  exists k, candidate x e = Some k.
Proof.
  intros X T. pose proof (adjacent x e m X T) as A.
  pose proof (neighbours (x*decimalFactor e) _ (step_pos e)) as P.
  rewrite candidate_pair. cbv zeta in *.
  set (q := x*decimalFactor e / decimalStep e) in *.
  set (a := nearest (x*decimalFactor e) (decimalStep e)) in *.
  destruct A as [L R]. destruct (roundTrips x a e) eqn:E;[eauto|].
  destruct (a =? q) eqn:H.
  - apply Z.eqb_eq in H. rewrite H in E. rewrite R;[eauto|].
    destruct (Z_le_gt_dec m q);[specialize (L ltac:(lia));congruence|lia].
  - apply Z.eqb_neq in H. assert (B:a=q+1) by lia. rewrite B in E.
    rewrite L;[eauto|]. destruct (Z_le_gt_dec m q);[lia|].
    specialize (R ltac:(lia));congruence.
Qed.
Theorem candidate_best x e k m :
  0 < x -> candidate x e = Some k -> roundTrips x m e = true ->
  let n := x*decimalFactor e in let d := decimalStep e in
  Z.abs (n-d*k) <= Z.abs (n-d*m).
Proof.
  intros X. rewrite candidate_pair. cbv zeta.
  set (n:=x*decimalFactor e). set (d:=decimalStep e).
  assert (D:0<d) by apply step_pos.
  pose proof (neighbours n d D) as P. set (q:=n/d) in *. set (a:=nearest n d) in *.
  destruct (roundTrips x a e) eqn:E.
  { inversion 1;subst k. intros _. now apply minimum_error. }
  intros C T. destruct (adjacent x e m X T) as [L R]. fold n d q in L,R.
  pose proof (Z.div_mod n d ltac:(lia)) as U. fold q in U.
  pose proof (Z.mod_pos_bound n d D).
  destruct (a =? q) eqn:B.
  - apply Z.eqb_eq in B. rewrite B in E.
    assert (q < m) by (destruct (Z_le_gt_dec m q);[specialize (L ltac:(lia));congruence|lia]).
    rewrite R in C by assumption. inversion C;subst. nia.
  - apply Z.eqb_neq in B. replace a with (q+1) in E by lia.
    assert (m <= q) by (destruct (Z_le_gt_dec m q);[lia|specialize (R ltac:(lia));congruence]).
    rewrite L in C by assumption. inversion C;subst. nia.
Qed.
Theorem no_coarser_grid fuel x start m e :
  0 < x -> chooseDecimal fuel x start = Some (m,e) ->
  forall i k, e < i <= start -> roundTrips x k i = false.
Proof.
  intros X H i k I. apply not_true_iff_false. intro K.
  destruct (candidate_complete _ _ _ X K) as [j J].
  rewrite (proj2 (proj2 (grid_selection _ _ _ _ _ H)) i I) in J. discriminate.
Qed.

Theorem candidate_even_tie x e k m :
  0 < x -> candidate x e = Some k -> roundTrips x m e = true -> k <> m ->
  let n := x*decimalFactor e in let d := decimalStep e in
  Z.abs (n-d*k) = Z.abs (n-d*m) -> Z.even k = true.
Proof.
  intros X C T K. pose proof (candidate_back _ _ _ C) as S.
  destruct (adjacent x e m X T) as [L R].
  destruct (adjacent x e k X S) as [U V].
  cbv zeta. set (n:=x*decimalFactor e). set (d:=decimalStep e). intro E.
  assert (D:0<d) by apply step_pos.
  pose proof (neighbours n d D) as P. set (q:=n/d) in *.
  fold n d q in L,R,U,V. pose proof (Z.div_mod n d ltac:(lia)) as W.
  fold q in W. pose proof (Z.mod_pos_bound n d D).
  assert (A : (m <= q /\ q < k) \/ (k <= q /\ q < m)).
  { destruct (Z.abs_spec (n-d*k)),(Z.abs_spec (n-d*m));nia. }
  assert (B:roundTrips x (nearest n d) e = true).
  { destruct P as [-> | ->];destruct A as [[F G]|[F G]];auto. }
  rewrite candidate_pair in C. fold n d in C. rewrite B in C.
  inversion C;subst k.
  destruct (nearest_even n d D) as [M F]. apply F. cbn zeta in *.
  destruct (Z.abs_spec (n-d*nearest n d)),(Z.abs_spec (n-d*m));nia.
Qed.

(* Every other grid point is at least one part in 2^53 away. At a
   binade boundary the lower neighbour attains this bound. *)
Lemma grid_gap m s p t :
  grid m s -> grid p t -> 2^s*m <> 2^t*p ->
  2^s*m <= 2^53 * Z.abs (2^s*m-2^t*p).
Proof.
  intros [S [M L]] [T [P K]] N.
  assert (W : 0 < 2^s) by (apply Z.pow_pos_nonneg;lia).
  destruct (Z_le_gt_dec s t) as [F|F].
  - replace t with (s+(t-s)) in N |- * by lia.
    rewrite Z.pow_add_r in N |- * by lia.
    rewrite <- Z.mul_assoc in N. rewrite <- (Z.mul_assoc (2^s) (2^(t-s)) p).
    rewrite <- Z.mul_sub_distr_l,Z.abs_mul,(Z.abs_eq (2^s)) by lia.
    assert (1 <= Z.abs (m-2^(t-s)*p)) by (destruct (Z.abs_spec (m-2^(t-s)*p));nia).
    nia.
  - assert (B : 2 * 2^t <= 2^s).
    { replace (2*2^t) with (2^(t+1)) by (rewrite Z.pow_add_r by lia;ring).
      apply Z.pow_le_mono_r;lia. }
    pose proof (Z.pow_pos_nonneg 2 t ltac:(lia) T).
    assert (D:2^52 <= m) by lia.
    assert (U: 2^t*p <= 2^t*(2^53-1)) by nia.
    rewrite Z.abs_eq;nia.
Qed.
Lemma rounds_to_grid n d m s :
  grid m s -> s <= 2045 -> 0 <= n -> 0 < d ->
  2^54 * Z.abs (n - d*(2^s*m)) < d*(2^s*m) ->
  units (round64 false n d) = 2^s*m.
Proof.
  intros G S N D A. pose proof (global_nearest _ _ _ _ N D G) as H.
  destruct (rounded_grid _ _ N D) as [p [t [Q R]]].
  assert (B:rounded n d = 2^s*m).
  { destruct (Z.eq_dec (2^s*m) (2^t*p)) as [E|E];[congruence|].
    pose proof (grid_gap _ _ _ _ G Q E) as W.
    apply (Z.mul_le_mono_nonneg_l _ _ d ltac:(lia)) in W.
    assert (comm:forall r, d*(2^53*r) = 2^53*(d*r)) by (intro;ring).
    rewrite comm in W. rewrite <- (Z.abs_eq d) in W at 2 by lia.
    rewrite <- Z.abs_mul,Z.mul_sub_distr_l in W. rewrite R in H.
    lia. }
  destruct (round_spec false n d N D) as [I U].
  assert (E:infinity (round64 false n d) = false).
  { apply not_true_iff_false. rewrite I,B.
    destruct G as [Z [M _]]. assert (2^s <= 2^2045) by (apply Z.pow_le_mono_r;lia).
    nia. }
  rewrite (proj1 (U E)). assumption.
Qed.

Lemma refined_grid e :
  decimalStep (e-17) * decimalFactor e * 10^17 =
  decimalStep e * decimalFactor (e-17).
Proof.
  unfold decimalStep,decimalFactor.
  rewrite <- !Z.mul_assoc,<- !Z.pow_add_r by lia.
  f_equal. f_equal. lia.
Qed.
Lemma nearby_candidate m s e :
  grid m s -> s <= 2045 -> 0 < 2^s*m ->
  decimalStep e <= 10 * (2^s*m) * decimalFactor e ->
  exists k, candidate (2^s*m) (e-17) = Some k.
Proof.
  intros G S X B.
  pose proof (factor_pos e) as E. pose proof (factor_pos (e-17)) as F.
  pose proof (step_pos (e-17)) as P.
  pose proof (refined_grid e) as U.
  assert (A: decimalStep (e-17) * 10^17 <= 10 * (2^s*m) * decimalFactor (e-17)).
  { apply Z.mul_le_mono_pos_r with (p:=decimalFactor e);[assumption|].
    apply Z.mul_le_mono_nonneg_r with (p:=decimalFactor (e-17)) in B;[|lia].
    nia. }
  set (n:=2^s*m * decimalFactor (e-17)).
  set (d:=decimalStep (e-17)).
  pose proof (proj1 (nearest_even n d P)) as H.
  set (k:=nearest n d) in *.
  assert (Q:0<n) by (unfold n;now apply Z.mul_pos_pos).
  assert (R: d * 10^17 <= 10*n) by (unfold n,d;nia).
  assert (K: 0 < k) by nia.
  apply (candidate_complete _ _ k X),trip_spec. split;[exact K|].
  apply rounds_to_grid;try assumption;[nia|].
  rewrite (Z.mul_comm (decimalFactor (e-17))),(Z.mul_comm k).
  fold n d. lia.
Qed.
Lemma search_reaches fuel x e i m :
  (i < fuel)%nat -> candidate x (e - Z.of_nat i) = Some m ->
  exists p, chooseDecimal fuel x e = Some p.
Proof.
  revert i e. induction fuel;intros [|i] e L H;try lia;
    cbn [chooseDecimal];destruct (candidate x e) eqn:C;try eauto.
  - rewrite Z.sub_0_r in H. congruence.
  - apply (IHfuel i (e-1));[lia|].
    replace (e-1-Z.of_nat i) with (e-Z.of_nat (S i)) by lia. assumption.
Qed.
Theorem eighteen_grids m s e :
  grid m s -> s <= 2045 -> 0 < 2^s*m ->
  decimalStep e <= 10 * (2^s*m) * decimalFactor e ->
  exists k j, chooseDecimal 18 (2^s*m) e = Some (k,j).
Proof.
  intros G S X B.
  destruct (nearby_candidate _ _ _ G S X B) as [k K].
  destruct (search_reaches 18 _ e 17 k ltac:(lia) K) as [[v j] A].
  eauto.
Qed.

From Coq Require Import String Numbers.DecimalString Numbers.DecimalPos.
Definition place d := 10 ^ Z.of_nat (String.length (NilEmpty.string_of_uint d)).
Lemma accumulated_digits d : forall p,
  Z.pos p * place d <= Z.pos (Pos.of_uint_acc d p) < (Z.pos p + 1)*place d.
Proof.
  unfold place. induction d;intro p;[cbn;lia|..];
    cbn [NilEmpty.string_of_uint String.length Pos.of_uint_acc];
    rewrite Nat2Z.inj_succ,Z.pow_succ_r by lia;
    match goal with |- _ <= Z.pos (Pos.of_uint_acc ?t ?a) < _ =>
      specialize (IHd a) end;
    repeat rewrite <- Pos2Z.inj_add in IHd;
    repeat rewrite <- Pos2Z.inj_mul in IHd;
    nia.
Qed.
Lemma leading_zero d t : Decimal.unorm d = Decimal.D0 t -> t = Decimal.Nil.
Proof.
  induction d;unfold Decimal.unorm in *;cbn [Decimal.nzhead] in *;try discriminate;try assumption;congruence.
Qed.
Lemma decimal_places x : 0 < x ->
  let p := 10 ^ Z.of_nat (String.length (decimalText x)) in x < p <= 10*x.
Proof.
  destruct x as [|p|p];try lia. intro H. cbv zeta.
  change (Z.pos p < place (Pos.to_uint p) <= 10*Z.pos p).
  pose proof (DecimalPos.Unsigned.of_to p) as A.
  pose proof (DecimalPos.Unsigned.to_of (Pos.to_uint p)) as B.
  rewrite A in B. change (Pos.to_uint p = Decimal.unorm (Pos.to_uint p)) in B.
  assert (N:forall t, Pos.to_uint p <> Decimal.D0 t).
  { intros t T. rewrite T in B. symmetry in B. apply leading_zero in B.
    subst. now apply (DecimalPos.Unsigned.to_uint_nonzero p). }
  clear B. destruct (Pos.to_uint p) as [|d|d|d|d|d|d|d|d|d|d];
    [discriminate|exfalso;now apply (N d)|..];
    cbn [Pos.of_uint] in A;injection A as E;subst p;
    match goal with |- Z.pos (Pos.of_uint_acc _ ?i) < _ <= _ =>
      pose proof (accumulated_digits d i) as D end;
    unfold place in *;cbn [NilEmpty.string_of_uint String.length];
    rewrite Nat2Z.inj_succ,Z.pow_succ_r by lia;lia.
Qed.

Definition firstGrid x :=
  Z.of_nat (String.length (decimalText x)) - Z.of_nat (String.length (decimalText unitScale)).
Lemma starting_bound x : 0 < x ->
  decimalStep (firstGrid x) <= 10*x*decimalFactor (firstGrid x).
Proof.
  intro X. assert (U:0<unitScale) by (unfold unitScale;lia).
  pose proof (decimal_places _ X) as A. pose proof (decimal_places _ U) as B.
  cbv zeta in A,B.
  set (a:=Z.of_nat (String.length (decimalText x))) in *.
  set (b:=Z.of_nat (String.length (decimalText unitScale))) in *.
  unfold decimalStep,decimalFactor,firstGrid. fold a b.
  assert (D: 10^(Z.max (a-b) 0) * 10^b = 10^a * 10^(Z.max (-(a-b)) 0)).
  { rewrite <- !Z.pow_add_r by (unfold a,b;lia). f_equal. lia. }
  assert (P:0 < 10^Z.max (a-b) 0) by (apply Z.pow_pos_nonneg;lia).
  assert (Q:0 < 10^Z.max (-(a-b)) 0) by (apply Z.pow_pos_nonneg;lia).
  nia.
Qed.
Lemma starting_lower x : 0 < x ->
  x * decimalFactor (firstGrid x) < 5 * decimalStep (firstGrid x).
Proof.
  intro X. pose proof (decimal_places _ X) as A. cbv zeta in A.
  set (a:=Z.of_nat (String.length (decimalText x))) in *.
  set (b:=Z.of_nat (String.length (decimalText unitScale))).
  assert (B : 10^b <= 5*unitScale).
  { change (10^324 <= 5*2^1074). lia. }
  unfold decimalStep,decimalFactor,firstGrid. fold a b.
  assert (D: 10^(Z.max (a-b) 0) * 10^b = 10^a * 10^(Z.max (-(a-b)) 0)).
  { rewrite <- !Z.pow_add_r by (unfold a,b;lia). f_equal. lia. }
  assert (P:0 < 10^Z.max (a-b) 0) by (apply Z.pow_pos_nonneg;lia).
  assert (Q:0 < 10^Z.max (-(a-b)) 0) by (apply Z.pow_pos_nonneg;lia).
  nia.
Qed.
Lemma coarser i j : j < i ->
  10 * decimalStep j * decimalFactor i <= decimalStep i * decimalFactor j.
Proof.
  intro L. unfold decimalStep,decimalFactor.
  replace (10*(unitScale*10^Z.max j 0)*10^Z.max (-i) 0)
    with (unitScale*(10^1*10^Z.max j 0*10^Z.max (-i) 0)) by ring.
  rewrite <- (Z.mul_assoc unitScale (10^Z.max i 0)).
  apply Z.mul_le_mono_nonneg_l;[unfold unitScale;lia|].
  rewrite <- !Z.pow_add_r by lia. apply Z.pow_le_mono_r;lia.
Qed.
Lemma grid_twice m s : grid m s ->
  exists p t, grid p t /\ 2^t*p = 2*(2^s*m).
Proof.
  intros [S [M L]]. destruct (Z_lt_ge_dec m (2^52)).
  - exists (2*m),s. split;[unfold grid;lia|ring].
  - exists m,(s+1). split;[unfold grid;lia|]. rewrite Z.pow_add_r by lia. ring.
Qed.
Lemma grid_ceiling m s i k :
  grid m s -> 0 < 2^s*m -> roundTrips (2^s*m) k i = true ->
  i <= firstGrid (2^s*m).
Proof.
  intros G X T. apply trip_spec in T as [K H].
  pose proof (step_pos i) as P. pose proof (factor_pos i) as Q.
  destruct (round_spec false (k*decimalStep i) (decimalFactor i) ltac:(nia) Q) as [_ R].
  assert (U:infinity (round64 false (k*decimalStep i) (decimalFactor i)) = false)
    by (apply finite_positive;lia).
  destruct (R U) as [_ [A _]]. rewrite H in A.
  destruct (grid_twice _ _ G) as [p [t [W V]]].
  specialize (A _ _ W). rewrite V in A.
  destruct (Z_le_gt_dec i (firstGrid (2^s*m))) as [F|F];[exact F|].
  pose proof (starting_lower _ X) as B.
  pose proof (coarser i (firstGrid (2^s*m)) ltac:(lia)) as C.
  pose proof (factor_pos (firstGrid (2^s*m))) as D.
  assert (Y:decimalStep i < 2*(2^s*m)*decimalFactor i) by nia.
  nia.
Qed.

Lemma selected_candidate fuel x e k j :
  chooseDecimal fuel x e = Some (k,j) -> candidate x j = Some k.
Proof.
  revert e. induction fuel;intro e;cbn [chooseDecimal];[discriminate|].
  destruct (candidate x e) eqn:E;[inversion 1;subst;assumption|apply IHfuel].
Qed.
Definition distance x e k := Z.abs (x*decimalFactor e-decimalStep e*k).
Theorem decimal_selection sign p r :
  valid_binary 53 1024 (S754_finite sign p r) = true ->
  let x := units (S754_finite sign p r) in
  exists k j, chooseDecimal 18 x (firstGrid x) = Some (k,j) /\
    magnitudeText x = displayGrid k j /\ roundTrips x k j = true /\
    (forall m e, roundTrips x m e = true -> e <= j) /\
    (forall m, roundTrips x m j = true -> distance x j k <= distance x j m) /\
    (forall m, roundTrips x m j = true -> k <> m ->
       distance x j k = distance x j m -> Z.even k = true).
Proof.
  intro V. cbn [units]. cbv zeta.
  set (s:=r+1074).
  replace r with (s-1074) in V by (unfold s;lia).
  apply encoding_iff in V as [G S].
  assert (X:0 < 2^s*Z.pos p).
  { apply Z.mul_pos_pos;[apply Z.pow_pos_nonneg;unfold grid in *;lia|lia]. }
  destruct (eighteen_grids _ _ _ G S X (starting_bound _ X)) as [k [j C]].
  pose proof (selected_candidate _ _ _ _ _ C) as A.
  exists k,j. split;[exact C|]. split;[unfold magnitudeText;unfold firstGrid in C;now rewrite C|].
  split;[now apply candidate_back|]. split.
  - intros m e R. pose proof (grid_ceiling _ _ _ _ G X R).
    destruct (Z_le_gt_dec e j);[assumption|].
    rewrite (no_coarser_grid _ _ _ _ _ X C e m ltac:(lia)) in R. discriminate.
  - split;intros m R;[apply (candidate_best _ _ _ _ X A R)|apply (candidate_even_tie _ _ _ _ X A R)].
Qed.
