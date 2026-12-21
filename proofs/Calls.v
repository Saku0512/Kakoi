(* Unbounded small-step calls, including mutual recursion. Calls do not
   embed a callee body or fix a recursion depth. *)
From Coq Require Import List Bool Arith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions.
Import ListNotations.
Set Implicit Arguments.

Inductive block :=
| Return
| Delay (next : unit -> block)
| Do (op : instruction) (k : block)
| If (yes no : block)
| Invoke (id arity : nat) (k : block)
| Guard (x : nat) (test : Sets.pred datum) (yes no : block).
Record procedure := Proc {
  parameters : list sort ; returns : sort ; schema : declarations ; body : block
}.
Definition program := list procedure.
Definition bindArgs (vs : stack) : Runtime.locals := fun i =>
  match nth_error (rev vs) i with
  | Some p => Occupied (installed p)
  | None => Vacant end.
Definition entry ts : context := fun m =>
  exists vs, Forall2 fits ts vs /\ m = bindArgs vs.
Definition guarded (K : context) x (test : Sets.pred datum) b : context :=
  fun m => K m /\ exists p, m x = Occupied p /\ test (content p) = Some b.
Lemma narrow K x test A : holdsAt K x A ->
  holdsAt (guarded K x test true) x (refine test A).
Proof.
  intros H m [W [p [P T]]]. destruct (H m W) as [q [Q V]].
  rewrite P in Q. inversion Q; subst q. exists p. split; [exact P|split; assumption].
Qed.
Lemma argument_bound ts x A :
  nth_error (rev ts) x = Some A -> holdsAt (entry ts) x A.
Proof.
  intros E m [vs [F ->]]. unfold bindArgs.
  assert (R : Forall2 fits (rev ts) (rev vs)).
  { clear E. induction F; cbn; [constructor|apply Forall2_app; auto]. }
  revert x E. induction R; intros i E; destruct i; cbn in *; try discriminate.
  - inversion E; subst. eexists. split; [reflexivity|assumption].
  - eauto.
Qed.

(* Signatures list arguments in stack order. A call may keep unrelated
   operands below its arguments for use after the return. *)
Inductive checks (P : program) (D : declarations) (R : sort) :
    context -> list sort -> block -> Prop :=
| EndBlock K : checks P D R K [R] Return
| Operation K s op J t k :
    effect D K s op J t -> checks P D R J t k -> checks P D R K s (Do op k)
| Conditional K s y n :
    checks P D R K s y -> checks P D R K s n ->
    checks P D R K (bools::s) (If y n)
| Narrow K s x A test y n : holdsAt K x A ->
    checks P D R (guarded K x test true) s y ->
    checks P D R (guarded K x test false) s n ->
    checks P D R K s (Guard x test y n)
| Call K s i f k : nth_error P i = Some f ->
    checks P D R K (returns f::s) k ->
    checks P D R K (parameters f ++ s) (Invoke i (length (parameters f)) k)
| Delayed K s f : (forall u, checks P D R K s (f u)) -> checks P D R K s (Delay f)
| Weaken (K J : context) s t k :
    (forall m, K m -> J m) ->
    Forall2 (fun A B : sort => forall v, A v -> B v) s t ->
    checks P D R J t k -> checks P D R K s k.
Definition parameter_types D (ts : list sort) :=
  forall i A, nth_error (rev ts) i = Some A ->
  forall v, A v -> declared D i v.
Lemma entry_resident D ts m :
  parameter_types D ts -> entry ts m -> resident D m.
Proof.
  intros C H i v E.
  destruct (nth_error (rev ts) i) as [A|] eqn:X.
  - destruct (@argument_bound ts i A X m H) as [p [P F]].
    rewrite E in P. inversion P; subst. apply (C i A X). exact F.
  - destruct H as [vs [V ->]]. unfold bindArgs in E.
    apply nth_error_None in X.
    assert (L : length ts = length vs).
    { clear E X C. induction V; cbn; auto. }
    rewrite length_rev,L,<-length_rev in X. apply nth_error_None in X.
    rewrite X in E. discriminate.
Qed.
Definition linked (P : program) :=
  forall i f, nth_error P i = Some f ->
  parameter_types (schema f) (parameters f) /\
  checks P (schema f) (returns f) (entry (parameters f)) [] (body f).
Lemma widen s t vs :
  Forall2 (fun A B : sort => forall v, A v -> B v) s t ->
  Forall2 fits s vs -> Forall2 fits t vs.
Proof.
  intros H. revert vs. induction H; intros vs F; inversion F; subst; constructor; auto.
  unfold fits in *. auto.
Qed.

Record saved := Save { bindings : Runtime.locals ; below : stack ; rest : block }.
Inductive control :=
| Run (k : block) (m : Runtime.locals) (vs : stack) (cs : list saved)
| Finished (p : item) | Failed (e : fault) | Stuck.
Record machine := Machine { pc : control ; shared : world }.
Definition resume (v : item) cs w :=
  if alive w v then
    match cs with
    | [] => Machine (Finished v) w
    | Save m vs k::tail => Machine (Run k m (v::vs) tail) w end
  else Machine (Failed DeadlineReached) w.
Definition guardStep m vs cs w x (test : Sets.pred datum) y n :=
  match m x with
  | Occupied v =>
    match observe w v with
    | ok (p,t) =>
      match test (content p) with
      | Some b => Machine (Run (if b then y else n) m vs cs) t
      | None => Machine (Failed PredicateFailed) t end
    | fail e => Machine (Failed e) w | stuck => Machine Stuck w end
  | _ => Machine Stuck w end.
Definition step (P : program) a :=
  let '(Machine c w) := a in
  match c with
  | Run k m vs cs =>
    match k with
    | Delay f => Machine (Run (f tt) m vs cs) w
    | Return => match vs with [v] => resume v cs w | _ => Machine Stuck w end
    | Do op next =>
      match stepOp op (Frame m vs w) with
      | ok f => Machine (Run next (regs f) (args f) cs) (global f)
      | fail e => Machine (Failed e) w
      | stuck => Machine Stuck w end
    | If y n =>
      match vs with
      | v::tail =>
        if alive w v then
          match content v with
          | Truth b => Machine (Run (if b then y else n) m tail cs) w
          | _ => Machine Stuck w end
        else Machine (Failed DeadlineReached) w
      | [] => Machine Stuck w end
    | Guard x test y n => guardStep m vs cs w x test y n
    | Invoke i count next =>
      match nth_error P i with
      | Some f =>
        if (count =? length (parameters f)) && (count <=? length vs) then
          if forallb (alive w) (firstn count vs) then
            Machine (Run (body f) (bindArgs (firstn count vs)) []
                      (Save m (skipn count vs) next::cs)) w
          else Machine (Failed DeadlineReached) w
        else Machine Stuck w
      | None => Machine Stuck w end
    end
  | _ => a end.

Inductive suspended (P : program) (T : sort) : sort -> list saved -> Prop :=
| Bottom : suspended P T T []
| Waiting D R A K s m vs k tail :
    checks P D R K (A::s) k -> K m -> Forall2 fits s vs -> resident D m ->
    suspended P T R tail -> suspended P T A (Save m vs k::tail).
Inductive invariant (P : program) (T : sort) : control -> Prop :=
| Running D R K s m vs k cs :
    checks P D R K s k -> K m -> Forall2 fits s vs -> resident D m -> suspended P T R cs ->
    invariant P T (Run k m vs cs)
| Success v : fits T v -> invariant P T (Finished v)
| Diagnostic e : invariant P T (Failed e).

Definition good P T w a := invariant P T (pc a) /\ extends w (shared a).
Lemma guard_preservation P D T R K s x A test y n m vs cs w :
  holdsAt K x A -> checks P D R (guarded K x test true) s y ->
  checks P D R (guarded K x test false) s n ->
  K m -> Forall2 fits s vs -> resident D m -> suspended P T R cs ->
  good P T w (guardStep m vs cs w x test y n).
Proof.
  intros H Y N W F B0 S. destruct (H m W) as [v [E V]].
  unfold guardStep. rewrite E. pose proof (observed_safe w v A V) as O.
  destruct (observe w v) as [[p t]|e|] eqn:B.
  - destruct (observation_spends w v B) as [C [X _]]. rewrite C.
    destruct (test (content v)) as [[|]|] eqn:L; split; try exact X.
    + eapply Running; [exact Y|split; [exact W|eauto]|exact F|exact B0|exact S].
    + eapply Running; [exact N|split; [exact W|eauto]|exact F|exact B0|exact S].
    + constructor.
  - split; [constructor|apply extends_refl].
  - exact (False_rect _ O).
Qed.

Lemma return_safe P T R cs v w :
  suspended P T R cs -> fits R v -> good P T w (resume v cs w).
Proof.
  intros S V. unfold resume. destruct (alive _ _); [|split; [constructor|apply extends_refl]].
  inversion S; subst; split; try apply extends_refl.
  - now constructor.
  - eapply Running; eauto.
Qed.

Theorem block_step P D R K s k T :
  linked P -> checks P D R K s k ->
  forall m vs cs w, K m -> Forall2 fits s vs -> resident D m -> suspended P T R cs ->
    good P T w (step P (Machine (Run k m vs cs) w)).
Proof.
  intros L C. induction C; intros m vs cs w W F B0 S; cbn [step].
  - unstack. inversion tail; subst. eapply return_safe; eauto.
  - pose proof (instruction_preservation H (f:=Frame m vs w) (conj W F)) as E.
    destruct (stepOp op (Frame m vs w)) as [f|e|] eqn:B.
    + destruct E as [[M A] X]. pose proof (@registers_preserved _ _ _ _ _ _ m vs w f H W F B0 B) as Rg. split; [eapply Running; eauto|exact X].
    + split; [constructor|apply extends_refl].
    + exact (False_rect _ E).
  - unstack. destruct (alive _ _); [|split; [constructor|apply extends_refl]].
    destruct head as [b ->]. split; [destruct b; eapply Running; eauto|apply extends_refl].
  - eapply guard_preservation; eauto.
  - rewrite H,Nat.eqb_refl. destruct (split_stack (parameters f) s F) as [N [U V]].
    apply Nat.leb_le in N. rewrite N. cbn [andb].
    destruct (forallb _ _); [|split; [constructor|apply extends_refl]].
    split; [|apply extends_refl].
    eapply Running; [exact (proj2 (L _ _ H))|eexists; split; [exact U|reflexivity]|constructor| |].
    + eapply entry_resident; [exact (proj1 (L _ _ H))|eexists; split; [exact U|reflexivity]].
    + eapply Waiting; eauto.
  - split;[eapply Running;eauto|apply extends_refl].
  - apply IHC; eauto using widen.
Qed.
Theorem preservation P T a : linked P -> invariant P T (pc a) ->
  good P T (shared a) (step P a).
Proof.
  intros L I. destruct a as [c w]. cbn in I. inversion I; subst.
  - eapply block_step; eauto.
  - split; [constructor; assumption|apply extends_refl].
  - split; [constructor|apply extends_refl].
Qed.

Fixpoint run P n a :=
  match n with 0 => a | S k => step P (run P k a) end.
Definition initial P i w :=
  match nth_error P i with
  | Some f => Machine (Run (body f) (bindArgs []) [] []) w
  | None => Machine Stuck w end.
Theorem every_prefix P i f w n :
  linked P -> nth_error P i = Some f -> parameters f = [] ->
  good P (returns f) w (run P n (initial P i w)).
Proof.
  intros L E Z. induction n as [|n IH]; cbn [run].
  - unfold initial. rewrite E. split; [|apply extends_refl].
    eapply Running; [exact (proj2 (L _ _ E))| |constructor| |constructor].
    + rewrite Z. exists []. split; [constructor|reflexivity].
    + eapply entry_resident; [exact (proj1 (L _ _ E))|]. rewrite Z. exists []. split; [constructor|reflexivity].
  - destruct IH as [V X]. destruct (preservation _ L V) as [U Y].
    split; [exact U|eapply extends_trans; eauto].
Qed.
Corollary program_safety P i f w n :
  linked P -> nth_error P i = Some f -> parameters f = [] ->
  let a := run P n (initial P i w) in
  pc a <> Stuck /\
  (forall v, pc a = Finished v -> returns f (content v)) /\
  extends w (shared a).
Proof.
  intros L E Z a. destruct (@every_prefix P i f w n L E Z) as [I X].
  change (invariant P (returns f) (pc a)) in I.
  split; [intro B; rewrite B in I; inversion I|]. split; [|exact X].
  intros v V. rewrite V in I. inversion I; assumption.
Qed.
Theorem failure_stops P e w n :
  run P n (Machine (Failed e) w) = Machine (Failed e) w.
Proof. induction n; cbn; [reflexivity|now rewrite IHn]. Qed.
Theorem no_rollback P n a e :
  pc (run P n a) = Failed e ->
  forall k, run P (n+k) a = Machine (Failed e) (shared (run P n a)).
Proof.
  intros E k. induction k.
  - rewrite Nat.add_0_r. destruct (run P n a); cbn in *; now subst.
  - rewrite Nat.add_succ_r. cbn. now rewrite IHk.
Qed.
