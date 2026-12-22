From Coq Require Import List Bool ZArith Lia.
Require Import Kakoi Domains Runtime Spans SpanLaws ModuleCheck Rules Schema Values
  BoundLaws Verdicts WriteLaws DraftReports.
Open Scope Z_scope.

Lemma denotes_iff xs z : denotes xs z <-> inclZ z xs = true.
Proof.
  unfold denotes,inclZ. rewrite existsb_exists. split.
  - intros [l [h [I B]]]. exists (l,h). split;auto.
    now rewrite andb_true_iff,!Z.leb_le.
  - intros [[l h] [I B]]. rewrite andb_true_iff,!Z.leb_le in B. eauto.
Qed.
Definition toDecision {A} (r:diagnosed A) :=
  match r with Accepted _ => Allowed
  | Rejected d => match cause d with
    | ConstraintViolation => Disjoint | MissingEvidence => Uncertain | _ => Unexpected end end.
Lemma witnesses xs ys :
  (outside xs ys <-> exists z, denotes xs z /\ ~ denotes ys z) /\
  (insideBoth xs ys <-> exists z, denotes xs z /\ denotes ys z).
Proof.
  unfold outside,insideBoth. split;split;intros [z [I J]];exists z;
    try rewrite denotes_iff in I;try rewrite denotes_iff in J;rewrite ?denotes_iff;split;auto;try congruence.
  destruct (inclZ z ys);intuition.
Qed.
Lemma verdict_decides A xs ys (r:diagnosed A) :
  rangeVerdict xs ys r -> decides (denotes xs) (denotes ys) (toDecision r).
Proof.
  destruct r as [a|e].
  - intros H. constructor. intros z I. apply denotes_iff. apply H. now apply denotes_iff.
  - intros [_ [_ H]]. cbn [toDecision].
    destruct (cause e);try contradiction.
    all: destruct (witnesses xs ys) as [O B];rewrite O,B in H;constructor;tauto.
Qed.
Theorem strict_decision_iff explicit d a xs ys :
  ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  nonemptySpans xs -> forall c, toDecision (checkWrite explicit d a) = c <->
    decides (denotes xs) (denotes ys) c.
Proof.
  intros O S K X Y F c.
  pose proof (verdict_decides _ _ _ _ (strict_write_exact explicit d a xs ys O S K X Y F)) as V.
  split;[now intros <-|eapply unique_decision;exact V].
Qed.
Theorem blocked_opaque i t m h flow :
  (exists r, In r (limits (info t)) /\ Runtime.kind r = ReadLimit /\ amount r = 0%nat) ->
  opaque (fun v => variable (Bind i t m v h flow)).
Proof.
  intros [r [I [K Z]]].
  assert (B:blockedFact t = true).
  { apply existsb_exists. exists r. split;auto. now rewrite K,Z. }
  intros a b. unfold variable,visibleFact. cbn [localType fact index hint]. now rewrite B.
Qed.

Require Import Scanning Modules Diagnostics.
Theorem inspected_redaction depth src ts d :
  recognizeFile depth src = Some ts -> hasRestrictions ts = true ->
  inspect depth src = Rejected d ->
  expectedSet d = None /\ possibleSet d = None /\ violations d = None.
Proof.
  intros R H. unfold inspect. rewrite R. destruct (resolveDetailed _ _) as [fs|e].
  - destruct (checkModule fs);[destruct (_ && _)|];inversion 1;subst;repeat split;reflexivity.
  - inversion 1;subst. unfold protect. rewrite H. repeat split;reflexivity.
Qed.
