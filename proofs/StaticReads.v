(* A closed deterministic prefix can expose a definite denial even when
   several aggregate components refer to the same counter. Stop before
   every entropy request, call or deferred loop. No execution fuel. *)
From Coq Require Import List Arith Bool.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language.
Import ListNotations.
Definition deterministicOp op :=
  match op with RandomFix _ _ | Generate _ | Sample _ => false | _ => true end.
Fixpoint permitted (k:block) m vs w :=
  match k with
  | Do op next =>
    if deterministicOp op then
      match stepOp op (Frame m vs w) with
      | ok f => permitted next (regs f) (args f) (global f)
      | fail PermissionDenied => false
      | _ => true end
    else true
  | If yes no =>
    match vs with p::tail =>
      if alive w p then match content p with
        | Truth true => permitted yes m tail w
        | Truth false => permitted no m tail w
        | _ => true end else true
    | [] => true end
  | _ => true end.
Definition prefixOK M :=
  match nth_error (compile M) (address M 0) with
  | Some f => permitted (Calls.body f) (bindArgs []) [] (World (fun _ => 0) 0 0 (fun _ => 0) [])
  | None => true end.
Lemma run_first P n a : run P (S n) a = run P n (step P a).
Proof. induction n;[reflexivity|]. cbn [run] in *. now rewrite IHn. Qed.
Lemma denial_prefix P cs k m vs w : permitted k m vs w = false ->
  exists n, pc (run P n (Machine (Run k m vs cs) w)) = Failed PermissionDenied.
Proof.
  revert m vs w. induction k as [|f IH|op k IH|y Y z N| |];intros m vs w H;
    cbn [permitted] in H;try discriminate.
  - destruct (deterministicOp op);[|discriminate].
    destruct (stepOp op _) as [f|e|] eqn:E;try discriminate.
    + destruct (IH _ _ _ H) as [n A]. exists (S n). rewrite run_first.
      cbn [step]. now rewrite E.
    + destruct e;try discriminate. exists 1. cbn [run step]. now rewrite E.
  - destruct vs as [|p tail];[discriminate|]. destruct (alive w p) eqn:E;[|discriminate].
    destruct (content p) eqn:C;try discriminate. destruct b.
    + destruct (Y _ _ _ H) as [n A]. exists (S n). rewrite run_first.
      cbn [step]. now rewrite E,C.
    + destruct (N _ _ _ H) as [n A]. exists (S n). rewrite run_first.
      cbn [step]. now rewrite E,C.
Qed.
Theorem denied_execution M : prefixOK M = false ->
  exists n, pc (Language.execute M 0 (World (fun _ => 0) 0 0 (fun _ => 0) []) n) =
    Failed PermissionDenied.
Proof.
  unfold prefixOK,Language.execute,initial.
  destruct (nth_error _ _) as [f|];[apply denial_prefix|discriminate].
Qed.
