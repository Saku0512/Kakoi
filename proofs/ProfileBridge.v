From Coq Require Import String List ZArith Lia.
Require Import Verdicts Modules Diagnostics DraftReports DraftProfiles ReportBridge.
Import ListNotations.
Open Scope string_scope.
Definition cancellationSource :=
  "fn cancel(x:int[0..9]){let z:int[0..0]=x-x;}fn main(){cancel(3);}".
Theorem cancellation_diagnostic :
  explain cancellationSource =
  Some (Issue MissingEvidence [FunctionSite "cancel";StatementSite 1;LocalSite "z";FlowSite]
        "" (Some [(0,0)]%Z) (Some [(-9,9)]%Z)).
Proof. vm_compute. reflexivity. Qed.
(* A function input is flow evidence even when it is immutable. The
   evidence changes the phase without moving the destination span. *)
Theorem cancellation_phase_and_path :
  option_map (fun d => (priority d,sourcePath d)) (explain cancellationSource) =
  Some (7%nat,[FunctionSite "cancel";StatementSite 1;LocalSite "z"]).
Proof. rewrite cancellation_diagnostic. reflexivity. Qed.
Theorem checker_profile e :
  decides (facts e 0 9) (interval 0 0) (toDecision (checkFileDetailed cancellationSource))
  <-> e = Intervals.
Proof.
  change (decides (facts e 0 9) (interval 0 0) Uncertain <-> e = Intervals).
  split.
  - destruct e;[auto|]. intro H.
    pose proof (unique_decision _ _ _ _ H (cancellation_precise 0 9)). discriminate.
  - intros ->. apply interval_uncertain;lia.
Qed.
(* Permitting more than one verdict gives a conformance relation,
   not a graph of the deterministic checker's output. *)
Theorem not_all_permitted_outcomes :
  ~ (forall c, toDecision (checkFileDetailed cancellationSource) = c <->
       conformsOnCancellation 0 9 c).
Proof.
  intro H. specialize (H Allowed).
  assert (E: conformsOnCancellation 0 9 Allowed) by
    (exists SharedOperand;apply cancellation_precise).
  apply H in E. change (Uncertain = Allowed) in E. discriminate.
Qed.
