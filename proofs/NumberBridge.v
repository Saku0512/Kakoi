From Coq Require Import ZArith Lia Bool Floats.SpecFloat.
Require Import DraftNumbers Binary64.
Open Scope Z_scope.
Lemma canonical_exact f : valid_binary 53 1024 f = true <-> canonical f.
Proof.
  destruct f as [b|b| |b m e];try (cbn;tauto).
  replace e with (e+1074-1074) at 1 by lia.
  rewrite encoding_iff. unfold grid,canonical. lia.
Qed.
Lemma step_growth s t : 0 <= s -> s < t -> 2^s * 2^53 <= 2^t * 2^52.
Proof.
  intros S H. replace (2^s * 2^53) with (2^(s+1)*2^52).
  - apply Z.mul_le_mono_nonneg_r;[lia|apply Z.pow_le_mono_r;lia].
  - rewrite Z.pow_add_r by lia. ring.
Qed.
Lemma spacing_unique n d s t :
  0 < d -> spacing n d s -> spacing n d t -> s=t.
Proof.
  unfold spacing. intros D [S [U L]] [T [V K]].
  destruct (Z.compare_spec s t);auto.
  - pose proof (Z.mul_le_mono_nonneg_l _ _ d ltac:(lia) (step_growth s t S H)).
    rewrite !Z.mul_assoc in H0. lia.
  - pose proof (Z.mul_le_mono_nonneg_l _ _ d ltac:(lia) (step_growth t s T H)).
    rewrite !Z.mul_assoc in H0. lia.
Qed.
Lemma closest_order n d x y : 0 < d -> closest n d x -> closest n d y -> x <= y.
Proof.
  intros D [A C] [B E]. destruct (Z_le_gt_dec x y);[assumption|].
  assert (M:d*(y+1)<=d*x) by (apply Z.mul_le_mono_nonneg_l;lia).
  rewrite Z.mul_add_distr_l,Z.mul_1_r in M.
  assert (P:n-d*y<=Z.abs (n-d*y)) by (destruct (Z.abs_spec (n-d*y));lia).
  assert (U: -(n-d*x)<=Z.abs (n-d*x)) by (destruct (Z.abs_spec (n-d*x));lia).
  assert (X:2*Z.abs (n-d*x)=d) by lia.
  assert (Y:2*Z.abs (n-d*y)=d) by lia.
  destruct (C X) as [i I],(E Y) as [j J].
  assert (V:d*(y+2)<=d*x) by (apply Z.mul_le_mono_nonneg_l;lia).
  rewrite Z.mul_add_distr_l in V. lia.
Qed.
Lemma closest_unique n d x y : 0 < d -> closest n d x -> closest n d y -> x=y.
Proof. intros. apply Z.le_antisymm;eapply closest_order;eassumption. Qed.
Lemma size_positive b m e : canonical (S754_finite b m e) ->
  0 < magnitude (S754_finite b m e).
Proof.
  unfold canonical,magnitude. intro H. apply Z.mul_pos_pos;[apply Z.pow_pos_nonneg|];lia.
Qed.
Lemma magnitude_lt b m e c p f :
  canonical (S754_finite b m e) -> canonical (S754_finite c p f) -> e < f ->
  magnitude (S754_finite b m e) < magnitude (S754_finite c p f).
Proof.
  unfold canonical,magnitude. intros A B E.
  pose proof (step_growth (e+1074) (f+1074) ltac:(lia) ltac:(lia)).
  assert (P:0 < 2^(e+1074)) by (apply Z.pow_pos_nonneg;lia).
  assert (Q:0 < 2^(f+1074)) by (apply Z.pow_pos_nonneg;lia).
  apply Z.lt_le_trans with (m:=2^(e+1074)*2^53);[apply Z.mul_lt_mono_pos_l;lia|].
  eapply Z.le_trans;[exact H|]. apply Z.mul_le_mono_nonneg_l;lia.
Qed.
Lemma magnitude_injective b m e c p f :
  canonical (S754_finite b m e) -> canonical (S754_finite c p f) ->
  magnitude (S754_finite b m e) = magnitude (S754_finite c p f) ->
  e=f /\ m=p.
Proof.
  intros A B E. destruct (Z.compare_spec e f) as [H|H|H].
  - subst. unfold magnitude in E. apply Z.mul_reg_l in E;[intuition congruence|].
    unfold canonical in A. apply Z.pow_nonzero;lia.
  - pose proof (magnitude_lt _ _ _ _ _ _ A B H);lia.
  - pose proof (magnitude_lt _ _ _ _ _ _ B A H);lia.
Qed.
Lemma encoding_unique b k x y : encoded b k x -> encoded b k y -> x=y.
Proof.
  intros [A [S [[G X]|[G [X P]]]]] [B [T [[H Y]|[H [Y Q]]]]];try lia;try congruence.
  destruct x as [a| | |a m e],y as [c| | |c p f];try contradiction;cbn [signBit] in *;subst c a.
  - reflexivity.
  - pose proof (size_positive _ _ _ B). cbn [magnitude] in X;lia.
  - pose proof (size_positive _ _ _ A). cbn [magnitude] in Y;lia.
  - destruct (magnitude_injective _ _ _ _ _ _ A B ltac:(congruence));congruence.
Qed.
Theorem rounds_unique b n d x y : 0 < d -> rounds b n d x -> rounds b n d y -> x=y.
Proof.
  intros D [s [m [A [B C]]]] [t [p [E [F G]]]].
  pose proof (spacing_unique _ _ _ _ D A E);subst t.
  assert (P:0<d*2^s) by (apply Z.mul_pos_pos;[assumption|apply Z.pow_pos_nonneg;unfold spacing in A;lia]).
  pose proof (closest_unique _ _ _ _ P B F);subst p.
  exact (encoding_unique _ _ _ _ C G).
Qed.

Lemma rounds_result b n d : 0 <= n -> 0 < d -> rounds b n d (round64 b n d).
Proof.
  intros N D. exists (shiftFor n d),(mant n d). split;[apply scale_bounds;assumption|].
  destruct (rounding_bounds n d N D) as [S [M L]].
  split.
  - assert (P:0<d*2^shiftFor n d) by (apply Z.mul_pos_pos;[assumption|apply Z.pow_pos_nonneg;lia]).
    destruct (nearest_even n _ P) as [B E]. split;[exact B|].
    intro H. apply Z.even_spec,E,H.
  - destruct (packed b _ _ S M L) as [U V]. unfold round64. cbv zeta.
    destruct (valid_binary _ _ _) eqn:G.
    + split;[apply canonical_exact;exact G|]. split.
      * unfold pack. destruct (mant n d =? 0),(mant n d =? 2^53);reflexivity.
      * right. split;[tauto|]. split;[exact U|].
        unfold pack. destruct (mant n d =? 0),(mant n d =? 2^53);exact Logic.I.
    + split;[exact Logic.I|]. split;[reflexivity|]. left. split;[lia|reflexivity].
Qed.
Theorem rounding_agrees b n d f : 0 <= n -> 0 < d ->
  (round64 b n d = f <-> rounds b n d f).
Proof.
  intros N D. split;[intros <-;apply rounds_result;assumption|].
  apply rounds_unique with (b:=b) (n:=n) (d:=d);[exact D|apply rounds_result;assumption].
Qed.
Lemma magnitude_nonnegative f : 0 <= magnitude f.
Proof. destruct f;try reflexivity. unfold magnitude. apply Z.mul_nonneg_nonneg;[apply Z.pow_nonneg|];lia. Qed.
Theorem addition_agrees x y f : add64 x y = f <-> plusRule x y f.
Proof.
  destruct x as [a|a| |a m e], y as [b|b| |b p t];cbn [add64 plusRule];
    try solve [intuition congruence | apply rounding_agrees;[apply Z.abs_nonneg|lia]].
  destruct a,b;cbn;intuition congruence.
Qed.
Theorem multiplication_agrees x y f : mul64 x y = f <-> productRule x y f.
Proof.
  destruct x,y;cbn [mul64 productRule];try solve [split; intro E;symmetry;exact E].
  all: apply rounding_agrees;[apply Z.mul_nonneg_nonneg;apply magnitude_nonnegative|lia].
Qed.
Theorem division_agrees x y f : canonical y -> (div64 x y = f <-> quotientRule x y f).
Proof.
  intros C. destruct x,y;cbn [div64 quotientRule];try solve [split; intro E;symmetry;exact E].
  all: apply rounding_agrees;[apply Z.mul_nonneg_nonneg;[apply magnitude_nonnegative|lia]|apply size_positive,C].
Qed.

Theorem subtraction_agrees x y f : add64 x (SFopp y) = f <-> plusRule x (flipped y) f.
Proof. rewrite addition_agrees. destruct y;reflexivity. Qed.
Lemma unsigned_order b m e c p f :
  canonical (S754_finite b m e) -> canonical (S754_finite c p f) ->
  Z.compare (magnitude (S754_finite b m e)) (magnitude (S754_finite c p f)) =
    match Z.compare e f with Eq => Pos.compare m p | r => r end.
Proof.
  intros A B. destruct (Z.compare_spec e f);subst.
  - unfold magnitude. rewrite <- Zmult_compare_compat_l;[reflexivity|].
    apply Z.lt_gt,Z.pow_pos_nonneg;unfold canonical in A;lia.
  - apply Z.compare_lt_iff. now apply magnitude_lt.
  - apply Z.compare_gt_iff. now apply magnitude_lt.
Qed.
Theorem order_agrees x y : canonical x -> canonical y -> SFcompare x y = numericOrder x y.
Proof.
  intros X Y. destruct x as [a|a| |a m e],y as [b|b| |b p f];try reflexivity.
  all: try pose proof (size_positive _ _ _ X) as A;
       try pose proof (size_positive _ _ _ Y) as B.
  all: try solve [destruct a,b;reflexivity].
  all: try solve [destruct a,b;cbn [SFcompare numericOrder scaled signBit];
       f_equal;symmetry;first [apply Z.compare_lt_iff|apply Z.compare_gt_iff];
       cbn [magnitude] in *;lia].
  pose proof (unsigned_order _ _ _ _ _ _ X Y) as U.
  destruct a,b;cbn [SFcompare numericOrder scaled signBit];f_equal;symmetry.
  - rewrite Z.compare_opp,Z.compare_antisym, U. destruct (e ?= f);reflexivity.
  - apply Z.compare_lt_iff. lia.
  - apply Z.compare_gt_iff. lia.
  - exact U.
Qed.

Require Import Kakoi Domains Literals.
Theorem literal_agrees b c p f : decimal b c p = Some f <->
  0 <= c /\ 0 <= p /\ rounds b (c * 2^1074) (10^p) f /\
  match f with S754_zero _ | S754_finite _ _ _ => True | _ => False end.
Proof.
  unfold decimal. cbv zeta. destruct (0<=?c) eqn:C,(0<=?p) eqn:P;
    try solve [cbn [andb];split;[discriminate|intros;rewrite ?Z.leb_le,?Z.leb_gt in C,P;lia]].
  apply Z.leb_le in C,P.
  rewrite <- rounding_agrees by (try apply Z.pow_pos_nonneg;lia).
  unfold round64,mant. cbn [andb].
  destruct (valid_binary 53 1024 _) eqn:G.
  - split.
    + injection 1 as E. subst f. split;[assumption|split;[assumption|split;[reflexivity|]]].
      unfold pack. repeat match goal with |- context[if ?b then _ else _] => destruct b end;exact Logic.I.
    + intuition congruence.
  - split;[discriminate|intros [_ [_ [<- H]]];contradiction].
Qed.
Definition operationRule op x y f :=
  match op with Add => plusRule x y f | Sub => plusRule x (flipped y) f
    | Mul => productRule x y f | Div => quotientRule x y f | Rem => False end.
Theorem numeric_operation op x y f : canonical y ->
  (pairEval (NumOp op) (Float x) (Float y) = ok (Float f) <-> operationRule op x y f).
Proof.
  intro C. destruct op;cbn [pairEval fop operationRule];
    rewrite <- ?subtraction_agrees, <- ?addition_agrees, <- ?multiplication_agrees,
      <- ?division_agrees by assumption;intuition congruence.
Qed.
