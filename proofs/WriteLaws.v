(* Three-way specification for strict integer writes. Inclusion,
   disjointness and partial overlap are properties of mathematical
   integers. No bound on cardinalities or enumeration is involved. *)
From Coq Require Import List Bool ZArith Lia String.
Require Import Kakoi Domains Spans SpanLaws ModuleCheck Rules Schema Values BoundLaws Verdicts.
Import ListNotations.
Open Scope Z_scope.
Definition included xs ys := forall z, inclZ z xs = true -> inclZ z ys = true.
Definition rangeVerdict {A} xs ys (r:diagnosed A) :=
  match r with
  | Accepted _ => included xs ys
  | Rejected d => possibleSet d = Some xs /\ expectedSet d = Some ys /\
    match cause d with
    | ConstraintViolation => outside xs ys /\ ~insideBoth xs ys
    | MissingEvidence => outside xs ys /\ insideBoth xs ys
    | _ => False end end.
Lemma plain_shape d ys : plainSpan d = Some ys ->
  kind d = Finite ys /\ extra (info d) = None.
Proof. unfold plainSpan. destruct (kind d),(extra (info d));inversion 1;auto. Qed.
Lemma range_shape a xs : known a = None -> rangeOf a = Some xs ->
  kind (label a) = Finite xs.
Proof.
  intros K. unfold rangeOf. rewrite K. destruct (_ && _);[discriminate|].
  intro P. exact (proj1 (plain_shape _ _ P)).
Qed.
Lemma finite_coverage a d xs ys :
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  nonemptySpans xs -> covered a d = subset xs ys.
Proof.
  intros K X Y F. pose proof (range_shape _ _ K X) as S.
  destruct (plain_shape _ _ Y) as [B E].
  unfold covered. rewrite K,X,Y,S,B,E. unfold eqTy.
  destruct sameTy as [T|T];[|now rewrite andb_false_r].
  inversion T;subst. rewrite (proj2 (subset_exact _ _ F) (fun z H => H)).
  apply orb_true_r.
Qed.
Lemma strict_actions d : strictDestination d = true ->
  belowAct (info d) = Strict /\ aboveAct (info d) = Strict.
Proof. unfold strictDestination. destruct (belowAct _),(aboveAct _);intros;auto;discriminate. Qed.
Lemma strict_bounds d a xs ys :
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  strictDestination d = true -> allowPolicy d a = true -> included xs ys.
Proof.
  intros K X Y S. destruct (plain_shape _ _ Y) as [B E].
  destruct (strict_actions d S) as [L H]. unfold allowPolicy.
  rewrite K,X,B,E,L,H. cbn [corrects andb].
  destruct ys as [|[l h] [|p rest]];try (rewrite andb_false_r;discriminate).
  intros C z Z. rewrite in_head. left. apply existsb_exists in Z as [q [I V]].
  apply forallb_forall with (x:=q) in C;[|exact I].
  cbn [corrects] in C. rewrite !orb_false_r,andb_true_iff,!Z.leb_le in C.
  rewrite andb_true_iff,!Z.leb_le in V. lia.
Qed.
Lemma strict_result explicit d a xs ys :
  ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  nonemptySpans xs ->
  match finishAt explicit d a with Some _ => true | _ => false end = subset xs ys.
Proof.
  intros O S K X Y F. destruct (plain_shape _ _ Y) as [B E].
  destruct (strict_actions d S) as [L H].
  unfold finishAt,finishOrdinary. cbv zeta. unfold ordinaryMatch in O.
  rewrite O,B,E,K,L,(finite_coverage _ _ _ _ K X Y F).
  destruct (subset xs ys) eqn:U.
  - destruct (true && _ && _);reflexivity.
  - assert (N:allowPolicy d a = false).
    { destruct (allowPolicy d a) eqn:A;[|reflexivity].
      pose proof (strict_bounds _ _ _ _ K X Y S A) as I.
      apply (proj2 (subset_exact _ _ F)) in I. congruence. }
    rewrite N,andb_false_r. reflexivity.
Qed.
Theorem strict_write_exact explicit d a xs ys :
  ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  nonemptySpans xs -> rangeVerdict xs ys (checkWrite explicit d a).
Proof.
  intros O S K X Y F. pose proof (strict_result explicit d a xs ys O S K X Y F) as U.
  unfold checkWrite. destruct (finishAt _ _ _).
  - exact (proj1 (subset_exact xs ys F) (eq_sym U)).
  - cbn [rangeVerdict writeIssue possibleSet expectedSet cause].
    unfold writeReason. rewrite O,K,X,Y,S. split;[reflexivity|split;[reflexivity|]].
    pose proof (evidence_exact xs ys F) as A. unfold rangeReason,evidence in *.
    rewrite <- U in A |- *. destruct (interZ xs ys);exact A.
Qed.

Lemma no_correction d v : strictDestination d = true -> actionFor d v = Strict.
Proof.
  intros S. destruct (strict_actions _ S) as [L H].
  unfold actionFor. rewrite L,H. destruct (wholePolicy (info d)),(endpoints d);try reflexivity.
  repeat match goal with |- context[if ?b then _ else _] => destruct b end;reflexivity.
Qed.
Lemma plain_predicate d ys z : plainSpan d = Some ys ->
  predicate d (Int z) = Some (inclZ z ys).
Proof.
  intros Y. destruct (plain_shape _ _ Y) as [B E].
  unfold predicate. rewrite B,E. change ((if inclZ z ys then Some true else Some false) = Some (inclZ z ys)).
  destruct (inclZ z ys); reflexivity.
Qed.
Theorem strict_constant_exact explicit d a z ys :
  ordinaryMatch d a = true -> strictDestination d = true ->
  known a = Some (Int z) -> plainSpan d = Some ys ->
  match checkWrite explicit d a with
  | Accepted _ => inclZ z ys = true
  | Rejected e => inclZ z ys = false /\ cause e = ConstraintViolation
  end.
Proof.
  intros O S K Y. destruct (plain_shape _ _ Y) as [B E].
  destruct (strict_actions d S) as [L H].
  pose proof (plain_predicate d ys z Y) as P.
  pose proof (no_correction d (Int z) S) as N.
  unfold checkWrite,finishAt,finishOrdinary. cbv zeta.
  pose proof O as OO. unfold ordinaryMatch in O.
  rewrite O,B,E,K,L. unfold covered,admits,allowPolicy. rewrite K,N,P.
  unfold validate,finishValue. rewrite P.
  destruct (inclZ z ys) eqn:I.
  - change (inhabits (Finite ys) (Int z) = true) in I.
    rewrite I. destruct (true && _ && _);reflexivity.
  - rewrite andb_false_r. change (false = false /\ writeReason d a (rangeOf a) = ConstraintViolation).
    unfold writeReason. rewrite OO,K,P,N. auto.
Qed.
