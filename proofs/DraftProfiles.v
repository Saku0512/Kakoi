(* Draft 0.2 permits stronger, sound evidence in addition to interval
   arithmetic. A single subtraction of an immutable unrestricted
   parameter suffices to distinguish the two proof capabilities. *)
From Coq Require Import ZArith Lia.
Require Import DraftReports.
Open Scope Z_scope.
Inductive evidence := Intervals | SharedOperand.
Definition interval l h x := l <= x <= h.
Definition cancellation l h z :=
  exists x, interval l h x /\ z = x - x.
Definition facts (e:evidence) l h :=
  match e with
  | Intervals => interval (l-h) (h-l)
  | SharedOperand => cancellation l h end.
Definition conformsOnCancellation l h (result:decision) :=
  exists e, decides (facts e l h) (interval 0 0) result.
Theorem sound_evidence e l h z :
  cancellation l h z -> facts e l h z.
Proof. destruct e;[intros [x [I ->]];unfold facts,interval in *;lia|auto]. Qed.
Theorem stronger e l h z : facts e l h z -> facts Intervals l h z.
Proof. destruct e;[auto|apply sound_evidence]. Qed.
Theorem cancellation_precise l h :
  decides (facts SharedOperand l h) (interval 0 0) Allowed.
Proof. constructor. intros z [x [I ->]]. unfold interval;lia. Qed.
Theorem interval_uncertain l h : l < h ->
  decides (facts Intervals l h) (interval 0 0) Uncertain.
Proof.
  intro H. constructor;unfold facts,interval.
  - exists (h-l);lia.
  - exists 0;lia.
Qed.
Theorem no_common_verdict l h : l < h ->
  ~ exists v, forall e, decides (facts e l h) (interval 0 0) v.
Proof.
  intros H [v U].
  pose proof (unique_decision _ _ _ _ (U SharedOperand) (cancellation_precise l h)).
  pose proof (unique_decision _ _ _ _ (U Intervals) (interval_uncertain l h H)). congruence.
Qed.
Theorem admissible_results l h v : l < h ->
  (conformsOnCancellation l h v <-> v = Allowed \/ v = Uncertain).
Proof.
  intro H. split.
  - intros [[|] R].
    + right. eapply unique_decision;[exact R|now apply interval_uncertain].
    + left. eapply unique_decision;[exact R|apply cancellation_precise].
  - intros [-> | ->];[exists SharedOperand;apply cancellation_precise|exists Intervals;now apply interval_uncertain].
Qed.
