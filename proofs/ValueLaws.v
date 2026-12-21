(* Extensional specifications for narrowing and value decisions. *)
From Coq Require Import List Bool String Lia ZArith.
Require Import Kakoi Domains Actions Spans SpanLaws ModuleCheck Rules Schema Values Expressions.
Import ListNotations.
Open Scope Z_scope.

Definition holdsComparison op (x z:Z) :=
  match op with Equal => x=z | Unequal => x<>z | Less => x<z | Greater => x>z
              | AtMost => x<=z | AtLeast => x>=z end.
Lemma complement_exact op x z :
  holdsComparison (complement op) x z <-> ~holdsComparison op x z.
Proof. destruct op;cbn;lia. Qed.
Lemma reverse_exact op x z :
  holdsComparison (reversed op) x z <-> holdsComparison op z x.
Proof. destruct op;cbn;lia. Qed.
Lemma slice_exact op z l h x : inclZ x (slice op z (l,h)) = true <->
  l <= x <= h /\ holdsComparison op x z.
Proof.
  destruct op;cbn [slice holdsComparison].
  - rewrite intersection_exact,!in_head. cbn. intuition lia.
  - rewrite difference_exact,<-not_true_iff_false,!in_head. cbn. intuition lia.
  - rewrite in_interval. lia.
  - rewrite in_interval. lia.
  - rewrite in_interval. lia.
  - rewrite in_interval. lia.
Qed.
Theorem narrowing_exact op z s x : inclZ x (flat_map (slice op z) s) = true <->
  inclZ x s = true /\ holdsComparison op x z.
Proof.
  induction s as [|[l h] s IH];[cbn;intuition discriminate|].
  cbn [flat_map]. rewrite in_concat,slice_exact,IH,in_head. tauto.
Qed.
Theorem guard_exact (yes rev:bool) op z s x :
  let c := if rev then reversed op else op in
  let decision := if rev then holdsComparison op z x else holdsComparison op x z in
  inclZ x (flat_map (slice (if yes then c else complement c) z) s) = true <->
    inclZ x s = true /\ (if yes then decision else ~decision).
Proof.
  destruct yes,rev;cbv zeta;rewrite narrowing_exact;try rewrite complement_exact;
    try rewrite reverse_exact;tauto.
Qed.

(* Exactly one repair attempt. A failed predicate is distinct from a
   negative test and must not invoke the repair function. *)
Theorem validation_exact t p f v y : validate t p f v = ok y <->
  inhabits t y = true /\ p y = Some true /\
    (v = y \/ (p v = Some false /\ f v = Some y)).
Proof.
  unfold validate,finishValue. destruct (p v) as [[]|] eqn:P.
  - destruct (inhabits t v) eqn:H;split;intro E;intuition congruence.
  - destruct (f v) as [w|] eqn:F;[|intuition congruence].
    destruct (inhabits t w) eqn:H;[|intuition congruence].
    destruct (p w) as [[]|] eqn:W;try rewrite H;intuition congruence.
  - intuition congruence.
Qed.
Theorem component_validation p xs : checkItems p xs = Some true <->
  Forall (fun x => p x = Some true) xs.
Proof.
  induction xs as [|x xs IH];[split;constructor|].
  cbn [checkItems]. rewrite Forall_cons_iff. destruct (p x) as [[]|];intuition congruence.
Qed.
Theorem field_validation ps xs : checkFields ps xs = Some true <->
  Forall2 (fun p a => p (snd a) = Some true) ps xs.
Proof.
  revert xs. induction ps as [|p ps IH];intros [|[i x] xs];cbn [checkFields];
    try (split;[discriminate|inversion 1]);try (split;constructor).
  destruct (p x) as [[]|] eqn:E;split;intro H;try discriminate.
  - constructor;[exact E|apply IH;assumption].
  - inversion H;subst. apply IH;assumption.
  - inversion H;subst. cbn in *. congruence.
  - inversion H;subst. cbn in *. congruence.
Qed.
Theorem ordinary_destination explicit dst a b :
  finishOrdinary explicit dst a = Some b ->
  (nominal (label a) = EmptyString \/ nominal (label a) = nominal dst) /\
  eraseWidth (kind (label a)) = eraseWidth (kind dst).
Proof.
  unfold finishOrdinary. destruct (_ && _) eqn:G;[|discriminate].
  apply andb_true_iff in G as [N B]. unfold eqTy in B.
  destruct (sameTy _ _);[|discriminate]. intros _. split;[|assumption].
  unfold anonymous in N. now rewrite orb_true_iff,!String.eqb_eq in N.
Qed.
