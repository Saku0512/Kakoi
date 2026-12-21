From Coq Require Import List Bool Arith ZArith Lia Floats.SpecFloat.
Require Import Kakoi Domains Escapes Scanning Literals DraftText DraftLexemes
  TextBridge NumberBridge.
Import ListNotations.
Open Scope nat_scope.
Definition numberValue v :=
  match v with Integer z => Int z | Binary x => Float x end.
Lemma dot_digit c d tail :
  (c =? 46) && digits d = true <-> hasFraction (c::d::tail).
Proof.
  rewrite andb_true_iff,Nat.eqb_eq,digit_exact. split.
  - intros [-> D]. exists d,tail;auto.
  - intros [x [xs [E D]]]. now inversion E.
Qed.
Lemma numeric_token xs v tail :
  numeral xs = Some (v,tail) -> exists a, v=numberValue a /\ numeralForm xs a tail.
Proof.
  unfold numeral. destruct (accumulate 0 0 xs) as [[z n] rest] eqn:E.
  apply accumulation_exact in E.
  destruct rest as [|c [|d more]].
  - inversion 1;subst. exists (Integer z). split;[reflexivity|].
    eapply Whole;[exact E|intros [x [ys [F _]]];discriminate].
  - inversion 1;subst. exists (Integer z). split;[reflexivity|].
    eapply Whole;[exact E|intros [x [ys [F _]]];discriminate].
  - destruct ((c =? 46) && digits d) eqn:D.
    + pose proof (proj1 (dot_digit c d more) D) as A.
      apply andb_true_iff in D as [C _]. apply Nat.eqb_eq in C;subst.
      destruct (accumulate z 0 (d::more)) as [[m k] rest] eqn:M.
      destruct (decimal false m (Z.of_nat k)) as [f|] eqn:R;[|discriminate].
      inversion 1;subst. apply accumulation_exact in M. apply literal_agrees in R as [P [_ [Q T]]].
      exists (Binary f). split;[reflexivity|]. eapply Decimal;[exact E|exact A|reflexivity|exact M|exact P|exact Q|exact T].
    + inversion 1;subst. exists (Integer z). split;[reflexivity|].
      eapply Whole;[exact E|]. rewrite <- dot_digit. congruence.
Qed.
Lemma number_complete xs a tail :
  numeralForm xs a tail -> numeral xs = Some (numberValue a,tail).
Proof.
  intros A. destruct A as [z n rest E H|z n rest ds m k tail f E H F M P R T];
    unfold numeral;apply accumulation_exact in E;rewrite E.
  - destruct rest as [|c [|d more]];try reflexivity.
    destruct ((c =? 46) && digits d) eqn:D;[exfalso;now apply H,dot_digit|reflexivity].
  - destruct H as [d [more [-> D]]]. inversion F;subst.
    rewrite (proj2 (dot_digit 46 d more) ltac:(exists d,more;auto)).
    apply accumulation_exact in M. rewrite M.
    assert (L:decimal false m (Z.of_nat k) = Some f) by
      (apply literal_agrees;split;[exact P|split;[lia|auto]]).
    now rewrite L.
Qed.
Theorem numeral_exact xs v tail :
  numeral xs = Some (v,tail) <-> exists a, v=numberValue a /\ numeralForm xs a tail.
Proof. split;[apply numeric_token|intros [a [-> A]];now apply number_complete]. Qed.
