(* The static credit pass checks an upper estimate on selected paths.
   State its obligations as inequalities, separately from the dynamic
   permission checks on the deterministic entry prefix. *)
From Coq Require Import List Bool ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language
  ModuleCheck Permissions StaticReads Contracts Schema SourceTypes.
Import ListNotations.
Open Scope Z_scope.
Definition sufficient (c:cost) r :=
  match Runtime.kind r with
  | ReadLimit => fst c <= Z.of_nat (amount r)
  | WriteLimit => snd c <= Z.of_nat (amount r)
  | Duration => True end.
Lemma credits_exact c rs :
  forallb (within c) rs = true <-> Forall (sufficient c) rs.
Proof.
  rewrite forallb_forall,Forall_forall. unfold within,sufficient.
  split;intros H r I;specialize (H r I);destruct (Runtime.kind r);auto;now apply Z.leb_le.
Qed.
Fixpoint funded b : Prop :=
  match b with
  | ExitWith _ | Back _ | ReturnOwner _ => True
  | StoreIn i e k => Forall (sufficient (costFrom i k)) (activated e) /\ funded k
  | MayEnd _ _ _ k | Discard _ k | OutputLine _ _ k | EndLife _ k
  | PassOwner _ _ _ k | Relocate _ _ k => funded k
  | Cond g y n => (truth g <> Some false -> funded y) /\ (truth g <> Some true -> funded n)
  | Iterate i s rs a k => (count s <> 0 -> Forall (sufficient (costFrom i a)) rs /\ funded a)
                           /\ funded k end.
Theorem funded_exact b : budgetsOK b = true <-> funded b.
Proof.
  induction b;cbn [budgetsOK funded];try assumption;try tauto.
  - now rewrite andb_true_iff,credits_exact,IHb.
  - destruct (truth g) as [[|]|];try rewrite andb_true_iff;intuition congruence.
  - rewrite !andb_true_iff,orb_true_iff,andb_true_iff,Z.eqb_eq,credits_exact,IHb1,IHb2.
    destruct (Z.eq_dec (count domain) 0);intuition.
Qed.
Definition outgoing (hs:headers) fs id i k :=
  exists h f, find (fun p => Nat.eqb (numberOf (snd p)) id) hs = Some h /\
    callee fs id = Some f /\
    forall r, In r (limits (info (returns (snd h)))) ->
    let c := costFrom i k in
    sufficient (match code f with
      | ExitWith e => (fst c + spentBy r (snd h) e, snd c)
      | _ => c end) r.
Lemma outgoing_exact hs fs id i k :
  callerUse hs fs id i k = true <-> outgoing hs fs id i k.
Proof.
  unfold callerUse,outgoing. destruct (find _ hs) as [[x h]|],(callee fs id) as [f|];
    try (split;[discriminate|intros [? [? [A [B _]]]];congruence]).
  rewrite forallb_forall. split.
  - intros H. exists (x,h),f. split;[reflexivity|split;[reflexivity|]].
    intros r I. specialize (H r I). cbn [snd]. destruct (code f);
      unfold within,sufficient in *;destruct (Runtime.kind r);auto;now apply Z.leb_le.
  - intros [p [q [A [B H]]]]. injection A as A;injection B as B;subst p q. intros r I.
    specialize (H r I). cbn [snd] in H. destruct (code f);
      unfold within,sufficient in *;destruct (Runtime.kind r);auto;now apply Z.leb_le.
Qed.
Fixpoint returnsFunded hs fs b : Prop :=
  match b with
  | StoreIn i e k => (forall id args, e = Invoke id args -> outgoing hs fs id i k) /\ returnsFunded hs fs k
  | PassOwner _ id i k => outgoing hs fs id i k /\ returnsFunded hs fs k
  | MayEnd _ _ _ k | Relocate _ _ k | EndLife _ k | Discard _ k | OutputLine _ _ k => returnsFunded hs fs k
  | Cond _ y n | Iterate _ _ _ y n => returnsFunded hs fs y /\ returnsFunded hs fs n
  | _ => True end.
Theorem returns_exact hs fs b : contractOK hs fs b = true <-> returnsFunded hs fs b.
Proof.
  induction b;cbn [contractOK returnsFunded];try assumption;try tauto;
    try solve [rewrite andb_true_iff,IHb1,IHb2;tauto|rewrite andb_true_iff,outgoing_exact,IHb;tauto].
  destruct e;try solve [rewrite IHb;split;[intro H;split;[intros;discriminate|assumption]|tauto]].
  rewrite andb_true_iff,outgoing_exact,IHb. split.
  - intros [A B]. split;[intros i' a' E;inversion E;subst;auto|assumption].
  - intros [A B]. split;[eapply A;reflexivity|assumption].
Qed.
Theorem contracts_exact hs fs :
  contracts hs fs = true <-> forall f, In f fs -> returnsFunded hs fs (code f).
Proof. unfold contracts. rewrite forallb_forall. setoid_rewrite returns_exact. reflexivity. Qed.

(* Only deterministic operations and live Boolean branches are traversed.
   A call, draw, deferred body or prior failure ends this static search. *)
Inductive denial : block -> frame -> Prop :=
| Refused op k f : deterministicOp op = true -> stepOp op f = fail PermissionDenied ->
    denial (Do op k) f
| Advance op k f g : deterministicOp op = true -> stepOp op f = ok g ->
    denial k g -> denial (Do op k) f
| Select y n b m p ps w : alive w p = true -> content p = Truth b ->
    denial (if b then y else n) (Frame m ps w) ->
    denial (If y n) (Frame m (p::ps) w).
Lemma denial_sound k f : denial k f -> permitted k (regs f) (args f) (global f) = false.
Proof.
  induction 1.
  - destruct f. cbn [permitted Actions.regs Actions.args Actions.global] in *. now rewrite H,H0.
  - destruct f. cbn [permitted Actions.regs Actions.args Actions.global] in *. now rewrite H,H0.
  - cbn [permitted Actions.regs Actions.args Actions.global] in *. rewrite H,H0. now destruct b.
Qed.
Theorem denial_exact k m vs w :
  permitted k m vs w = false <-> denial k (Frame m vs w).
Proof.
  split;[|exact (denial_sound k (Frame m vs w))].
  revert m vs w. induction k as [|f IH|op k IH|y Y n N| |];intros m vs w H;
    cbn [permitted] in H;try discriminate.
  - destruct (deterministicOp op) eqn:D;[|discriminate].
    destruct (stepOp op _) as [[m' vs' w']|e|] eqn:E;try discriminate.
    + eapply Advance;[exact D|exact E|]. now apply IH.
    + destruct e;try discriminate. now apply Refused.
  - destruct vs as [|p tail];[discriminate|]. destruct (alive w p) eqn:E;[|discriminate].
    destruct (content p) eqn:C;try discriminate.
    eapply Select;[exact E|exact C|]. destruct b;auto.
Qed.
Open Scope nat_scope.
Definition entryDenial M :=
  exists f, nth_error (compile M) (address M 0) = Some f /\
  denial (Calls.body f) (Frame (bindArgs []) [] (World (fun _ => 0) 0 0 (fun _ => 0) [])).
Theorem prefix_exact M : prefixOK M = true <-> ~entryDenial M.
Proof.
  unfold entryDenial,prefixOK. destruct (nth_error _ _) as [f|].
  - rewrite <- Bool.not_false_iff_true,denial_exact. split.
    + intros N [g [E H]]. inversion E;subst;contradiction.
    + intros N H. apply N. exists f;auto.
  - split;[intros _ [g [E _]];discriminate|auto].
Qed.
