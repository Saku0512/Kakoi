(* Transfer summaries for calls whose result is stored. Only a use of an
   incoming restriction can reduce its remaining credit. *)
From Coq Require Import List Bool ZArith Arith String.
Require Import Kakoi Domains Runtime Language ModuleCheck Permissions Schema SourceTypes.
Import ListNotations.
Open Scope nat_scope.
Definition carries r d := existsb (sameRequest r) (limits (info d)) ||
  existsb (fun c => existsb (sameRequest r) (limits (info (snd c)))) (children d).
Definition spentBy r (h:headerInfo) e :=
  fold_right Z.add 0%Z
    (map (fun p => if carries r (snd (snd p)) then readsAt (fst p) e else 0%Z)
         (List.combine (seq 0 (List.length (formals h))) (formals h))).
Definition callerUse (hs:headers) fs id i k :=
  match find (fun p => Nat.eqb (numberOf (snd p)) id) hs, callee fs id with
  | Some (_,h),Some f =>
    let c := costFrom i k in
    forallb (fun r => match code f with
      | ExitWith e => within ((fst c + spentBy r h e)%Z,snd c) r
      | _ => within c r end) (limits (info (returns h)))
  | _,_ => false end.
Fixpoint contractOK hs fs b :=
  match b with
  | StoreIn i (Invoke id _) k | PassOwner _ id i k =>
    callerUse hs fs id i k && contractOK hs fs k
  | MayEnd _ _ _ k | StoreIn _ _ k | Relocate _ _ k | EndLife _ k
  | Discard _ k | OutputLine _ _ k => contractOK hs fs k
  | Cond _ y n | Iterate _ _ _ y n => contractOK hs fs y && contractOK hs fs n
  | _ => true end.
Definition contracts hs fs := forallb (fun f => contractOK hs fs (code f)) fs.
Theorem returned_credit (hs:headers) fs id i k h f e r :
  find (fun p => Nat.eqb (numberOf (snd p)) id) hs = Some h ->
  callee fs id = Some f -> code f = ExitWith e ->
  callerUse hs fs id i k = true -> In r (limits (info (returns (snd h)))) ->
  Runtime.kind r = ReadLimit ->
  (fst (costFrom i k) + spentBy r (snd h) e <= Z.of_nat (amount r))%Z.
Proof.
  destruct h as [x h]. intros H F E. unfold callerUse. rewrite H,F,E. cbn zeta. rewrite forallb_forall. intros A R K.
  specialize (A r R). unfold within in A. rewrite K in A. apply Z.leb_le,A.
Qed.
