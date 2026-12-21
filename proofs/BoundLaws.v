(* Every representable pair of integer inputs falls within the inferred
   interval. Endpoints are interpreted over mathematical integers. *)
From Coq Require Import List ZArith Bool Lia.
Require Import Kakoi Domains Spans SpanLaws ModuleCheck Schema Values.
Import ListNotations.
Open Scope Z_scope.
Lemma multiply_bounds a b c d x y :
  a <= x <= b -> c <= y <= d ->
  Z.min (Z.min (a*c) (a*d)) (Z.min (b*c) (b*d)) <= x*y <=
  Z.max (Z.max (a*c) (a*d)) (Z.max (b*c) (b*d)).
Proof.
  intros X Y. split.
  - repeat rewrite Z.min_le_iff. destruct (Z_le_dec 0 y).
    + left. destruct (Z_le_dec 0 a);[left|right];nia.
    + right. destruct (Z_le_dec 0 b);[left|right];nia.
  - repeat rewrite Z.max_le_iff. destruct (Z_le_dec 0 y).
    + right. destruct (Z_le_dec 0 b);[right|left];nia.
    + left. destruct (Z_le_dec 0 a);[right|left];nia.
Qed.
Lemma admits_span s n : admits (simple (Finite s)) (Int n) = inclZ n s.
Proof. unfold admits,predicate. cbn. destruct (inclZ n s);reflexivity. Qed.
Theorem interval_arithmetic op u v a b c d x y z :
  hull u = Some (a,b) -> hull v = Some (c,d) ->
  a <= x <= b -> c <= y <= d -> (op = Add \/ op = Sub \/ op = Mul) ->
  pairEval (NumOp op) (Int x) (Int y) = ok (Int z) ->
  admits (inferred op u v) (Int z) = true.
Proof.
  intros A B X Y O E. unfold inferred. rewrite A,B.
  destruct O as [->|[->| ->]];inversion E;subst;
    rewrite admits_span;apply in_interval;try lia.
  now apply multiply_bounds.
Qed.
Lemma interval_formed l h : nonemptySpans (interval l h).
Proof.
  unfold interval. destruct (l <=? h) eqn:E;[apply Z.leb_le in E|constructor].
  constructor;[exact E|constructor].
Qed.
Lemma flatten_formed {A:Type} (f:A -> spans) xs :
  (forall x, nonemptySpans (f x)) -> nonemptySpans (flat_map f xs).
Proof.
  intro H. induction xs;[constructor|]. cbn [flat_map]. apply Forall_app. split;[apply H|assumption].
Qed.
Lemma subtraction_formed x y : nonemptySpans x -> nonemptySpans (diffZ x y).
Proof.
  intros H. destruct y;[exact H|]. cbn [diffZ fold_right]. unfold subtractZ.
  apply flatten_formed. intros. apply Forall_app. split;apply interval_formed.
Qed.
Lemma intersection_formed x y : nonemptySpans (interZ x y).
Proof. apply flatten_formed;intro. apply flatten_formed;intro. apply interval_formed. Qed.
Lemma empty_exact s : nonemptySpans s ->
  (s = [] <-> forall x, inclZ x s = false).
Proof.
  intro H. split;[intros ->;reflexivity|]. intros F. destruct s as [|[l h] s];[reflexivity|].
  inversion H;subst. specialize (F l). apply not_true_iff_false in F. rewrite in_head in F.
  cbn in *. exfalso. apply F. left. lia.
Qed.
Theorem subset_exact x y : nonemptySpans x ->
  (subset x y = true <-> forall z, inclZ z x = true -> inclZ z y = true).
Proof.
  intros X. assert (I : subset x y = true <-> diffZ x y = []).
  { unfold subset. destruct (diffZ x y);intuition congruence. }
  rewrite I,empty_exact by now apply subtraction_formed.
  split;intros H z;specialize (H z);rewrite <- not_true_iff_false,difference_exact in *;
    destruct (inclZ z x),(inclZ z y);intuition congruence.
Qed.

(* Evidence for an ordinary strict integer destination. Empty input
   describes an unreachable write, so inclusion has priority. *)
Inductive rangeDecision := Proven | Disjoint | Partial.
Definition evidence x y :=
  if subset x y then Proven else
  match interZ x y with [] => Disjoint | _ => Partial end.
Definition outside x y := exists z, inclZ z x = true /\ inclZ z y = false.
Definition insideBoth x y := exists z, inclZ z x = true /\ inclZ z y = true.
Lemma witness s : nonemptySpans s -> s <> [] -> exists z, inclZ z s = true.
Proof.
  intros H N. destruct s as [|[l h] s];[contradiction|].
  inversion H;subst. exists l. rewrite in_head. left. cbn in *. lia.
Qed.
Theorem evidence_exact x y : nonemptySpans x ->
  match evidence x y with
  | Proven => forall z, inclZ z x = true -> inclZ z y = true
  | Disjoint => outside x y /\ ~insideBoth x y
  | Partial => outside x y /\ insideBoth x y end.
Proof.
  intros X. unfold evidence. destruct (subset x y) eqn:S;[now apply subset_exact|].
  assert (O : outside x y).
  { unfold subset in S. assert (N:diffZ x y <> []) by (intros E;rewrite E in S;discriminate).
    destruct (witness _ (subtraction_formed _ _ X) N) as [z W].
    exists z. now apply difference_exact. }
  destruct (interZ x y) eqn:I;split;try assumption.
  - intros [z E]. apply intersection_exact in E. rewrite I in E. discriminate.
  - destruct (witness _ (intersection_formed x y) ltac:(rewrite I;discriminate)) as [z W].
    exists z. now apply intersection_exact.
Qed.
