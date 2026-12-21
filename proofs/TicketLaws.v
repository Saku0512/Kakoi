(* Ticket support for resolved ordinary writes. A failed predicate is
   not evidence that the candidate lies outside a refinement. *)
From Coq Require Import List Bool String Arith ZArith.
Require Import Kakoi Domains Spans ModuleCheck Rules Schema Values Verdicts WriteLaws
  Probability DrawLaws.
Import ListNotations.
Open Scope string_scope.
Definition ordinaryDestination d := match kind d with FamilyOf _ => False | _ => True end.
Lemma ordinary_finish explicit d a : ordinaryDestination d ->
  finishAt explicit d a =
  (let? v := finishOrdinary explicit d a in
   Some (Expr d false (addLimits (kind d) (limits (info d)) (tree v)) (known v))).
Proof. unfold ordinaryDestination,finishAt. destruct (kind d);auto;contradiction. Qed.
Lemma no_strict_policy d a p :
  known a = None -> extra (info d) = Some p -> strictDestination d = true ->
  allowPolicy d a = false.
Proof.
  intros K E S. destruct (strict_actions d S) as [L H]. unfold allowPolicy.
  rewrite K,E,L,H. cbn [corrects andb]. destruct (kind d);try reflexivity;
    try apply andb_false_r.
  match goal with |- context[match ?xs with [] => _ | _::_ => _ end] =>
    destruct xs as [|[l h] [|v vs]] end;
    destruct (rangeOf a);try reflexivity;apply andb_false_r.
Qed.
Lemma plain_refinement d p : extra (info d) = Some p -> plainSpan d = None.
Proof. unfold plainSpan. intros ->. destruct (kind d);reflexivity. Qed.
Lemma anonymous_coverage a d p :
  known a = None -> extra (info d) = Some p -> anonymous (label a) = true ->
  covered a d = ticketsPass d a.
Proof.
  intros K E A. unfold covered. rewrite K,E,(plain_refinement _ _ E).
  unfold anonymous in *. apply String.eqb_eq in A. rewrite A,String.eqb_sym.
  destruct (String.eqb "" (nominal d));destruct (rangeOf a);cbn [negb andb];now rewrite andb_false_r.
Qed.
Lemma refined_decision explicit d a p :
  ordinaryDestination d -> ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> extra (info d) = Some p -> anonymous (label a) = true ->
  match finishAt explicit d a with Some _ => true | _ => false end = ticketsPass d a.
Proof.
  intros D O S K E A. rewrite (ordinary_finish _ _ _ D).
  destruct (strict_actions d S) as [L H].
  unfold finishOrdinary. cbv zeta. unfold ordinaryMatch in O.
  rewrite O,(anonymous_coverage _ _ _ K E A),K,E,L,andb_false_r,(no_strict_policy d a p K E S).
  destruct (ticketsPass d a);[destruct (true && _ && _)|rewrite !andb_false_r];reflexivity.
Qed.

Definition everyTicket d xs (answer:bool) :=
  forall v, In v xs -> predicate d v = Some answer.
Lemma all_pass d xs : forallb (admits d) xs = true <-> everyTicket d xs true.
Proof.
  unfold everyTicket,admits. rewrite forallb_forall.
  split;intros A v H;specialize (A v H);destruct (predicate d v) as [[|]|];congruence.
Qed.
Lemma all_fail d xs : forallb (failsCheck d) xs = true <-> everyTicket d xs false.
Proof.
  unfold everyTicket,failsCheck. rewrite forallb_forall.
  split;intros A v H;specialize (A v H);destruct (predicate d v) as [[|]|];congruence.
Qed.
Definition lotteryVerdict d xs (r:diagnosed expr) :=
  match r with
  | Accepted _ => everyTicket d xs true
  | Rejected err => ~everyTicket d xs true /\
    match cause err with
    | ConstraintViolation => everyTicket d xs false
    | MissingEvidence => ~everyTicket d xs false
    | _ => False end end.
Theorem lottery_write_exact explicit d a p x xs t draw cert :
  ordinaryDestination d -> ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> extra (info d) = Some p -> anonymous (label a) = true ->
  tree a = @Lottery (x::xs) t draw cert ->
  lotteryVerdict d (x::xs) (checkWrite explicit d a).
Proof.
  intros D O S K E A T. pose proof (refined_decision explicit d a p D O S K E A) as R.
  unfold ticketsPass in R. rewrite T in R. unfold checkWrite. destruct (finishAt _ _ _).
  - exact (proj1 (all_pass d (x::xs)) (eq_sym R)).
  - cbn [lotteryVerdict writeIssue cause]. split.
    + rewrite <- all_pass. congruence.
    + unfold writeReason. rewrite O,K,(plain_refinement _ _ E).
      destruct (rangeOf a);unfold ticketReason;rewrite T,S;cbn [andb];
        destruct (forallb (failsCheck d) (x::xs)) eqn:F;rewrite <- all_fail;congruence.
Qed.
Theorem draws_exact d xs g b :
  realizes xs g -> (everyTicket d xs b <-> forall i, predicate d (g i) = Some b).
Proof.
  intros R. split.
  - intros H i. apply H. specialize (R i). unfold choose in R. eapply nth_error_In;eauto.
  - intros H v I. apply In_nth_error in I as [i E]. specialize (R i).
    unfold choose in R. rewrite Nat.mod_small in R by (apply nth_error_Some;congruence).
    rewrite E in R. injection R as R. now rewrite R.
Qed.

(* All ordinary destinations with a refinement, including aggregate
   invariants and user-defined predicates. A predicate may itself fail. *)
Definition concreteVerdict d v (r:diagnosed expr) :=
  match r with
  | Accepted _ => predicate d v = Some true
  | Rejected e =>
    match cause e with
    | ConstraintViolation => predicate d v = Some false
    | PredicateError => predicate d v = None
    | _ => False end end.
Lemma passes_shape d v : predicate d v = Some true -> inhabits (kind d) v = true.
Proof. unfold predicate. destruct (inhabits _ _);congruence. Qed.
Theorem concrete_write_exact explicit a d v p :
  ordinaryDestination d -> ordinaryMatch d a = true -> strictDestination d = true ->
  known a = Some v -> extra (info d) = Some p ->
  concreteVerdict d v (checkWrite explicit d a).
Proof.
  intros D O S K E. destruct (strict_actions _ S) as [L H].
  pose proof (no_correction d v S) as N.
  unfold checkWrite. rewrite (ordinary_finish _ _ _ D). unfold finishOrdinary. cbv zeta.
  pose proof O as M. unfold ordinaryMatch in O.
  rewrite O,K,E,L,andb_false_r. unfold covered,admits,allowPolicy. rewrite K,N.
  destruct (predicate d v) as [[|]|] eqn:P.
  - unfold validate,finishValue. rewrite P,(passes_shape _ _ P).
    destruct (true && _ && _);exact P.
  - rewrite andb_false_r. change
      (concreteVerdict d v (Rejected (writeIssue d a (rangeOf a)))).
    cbn [concreteVerdict cause writeIssue]. unfold writeReason. now rewrite M,K,P,N.
  - rewrite andb_false_r. change
      (concreteVerdict d v (Rejected (writeIssue d a (rangeOf a)))).
    cbn [concreteVerdict cause writeIssue]. unfold writeReason. now rewrite M,K,P.
Qed.
