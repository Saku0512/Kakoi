(* Relating a context of unvisited syntax to its compiled continuation. *)
From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime FamilyCheck Actions Calls Language
  Scheduling ModuleCheck Modules Direct.
Import ListNotations.
Set Implicit Arguments.
Fixpoint plug M (ks:work) : block :=
  match ks with
  | [] => Return
  | Visit e::k => Language.emit M e (plug M k)
  | Execute s::k => emitStmt M s (plug M k)
  | Actuals args::k => emitArgs M args (plug M k)
  | Primitive op::k => Do op (plug M k)
  | Enter f n::k => Calls.Invoke (address M f) n (plug M k)
  | DecideExpr a b::k => If (Language.emit M a (plug M k)) (Language.emit M b (plug M k))
  | DecideStmt a b::k => If (emitStmt M a (plug M k)) (emitStmt M b (plug M k))
  | FinishWrite x u::k => If (Do Drop (Do (Invalidate x) (plug M k)))
                              (Do (Unary u) (Do (WriteTo x []) (plug M k))) end.
Definition translate M r :=
  match r with
  | Leave => Return
  | Perform op k => Do op (plug M k)
  | Decide y n => If (plug M y) (plug M n)
  | Inspect x p y n => Guard x p (plug M y) (plug M n)
  | Dispatch id n k => Calls.Invoke (address M id) n (plug M k)
  | UnfoldBody f k => Delay (fun u => emitStmt M (f u) (plug M k)) end.
Lemma plug_see M b k : plug M (see b k) = observeIf b (plug M k).
Proof. destruct b;reflexivity. Qed.
Lemma focus_correct M e : forall k, translate M (focus e k) = Language.emit M e (plug M k)
.
Proof.
  revert e. fix IH 1. intros e k. destruct e;cbn [focus Language.emit];try reflexivity;
    try (rewrite IH;cbn [plug]; repeat (rewrite plug_see;cbn [plug]);reflexivity).
  destruct actuals;[reflexivity|]. rewrite IH. reflexivity.
Qed.
Lemma statement_correct M s : forall k,
  (match focusStmt s k with None => plug M k | Some r => translate M r end)
  = emitStmt M s (plug M k).
Proof.
  induction s;intro k;cbn [focusStmt emitStmt];try reflexivity;
    try (rewrite focus_correct;reflexivity).
  - destruct es;[reflexivity|]. rewrite focus_correct. reflexivity.
  - specialize (IHs1 (Execute s2::k)). cbn [plug] in IHs1.
    destruct (focusStmt s1 _) eqn:F;[exact IHs1|]. rewrite IHs2. exact IHs1.
Qed.
Theorem next_correct M k : translate M (next k) = plug M k.
Proof.
  induction k as [|h k IH];[reflexivity|].
  destruct h;cbn [next plug];try reflexivity;try apply focus_correct.
  - pose proof (statement_correct M s k) as H.
    destruct (focusStmt s k);[assumption|now rewrite IH].
  - destruct args;[assumption|]. rewrite focus_correct. reflexivity.
Qed.

Definition suspend M c := Save (env c) (operands c) (plug M (resumeAt c)).
Definition image M a :=
  Machine (match control a with
  | Active k m vs cs => Run (plug M k) m vs (map (suspend M) cs)
  | Done p => Finished p | Error e => Failed e | Undefined => Stuck end) (memory a).
Lemma lookup_address M id :
  nth_error M (address M id) = lookupName M id.
Proof.
  unfold address,lookupName,Language.names. induction M as [|f M IH];[reflexivity|].
  cbn [map locate find]. destruct (Nat.eqb _ _);[reflexivity|].
  destruct (locate _ _);exact IH.
Qed.
Lemma compiled_lookup M id :
  nth_error (compile M) (address M id) = option_map (compileDef M) (lookupName M id).
Proof. unfold compile. now rewrite nth_error_map,lookup_address. Qed.
Lemma initial_correspondence M id w :
  image M (start M id w) = initial (compile M) (address M id) w.
Proof. unfold start,initial. rewrite compiled_lookup. destruct (lookupName M id);reflexivity. Qed.
Lemma alive_rev w vs : forallb (alive w) (rev vs) = forallb (alive w) vs.
Proof.
  induction vs as [|p vs IH];[reflexivity|]. cbn. rewrite forallb_app,IH.
  cbn. rewrite andb_true_r,andb_comm. reflexivity.
Qed.
Lemma event_step M r m vs cs w :
  image M (takeStep M r m vs cs w) =
  step (compile M) (Machine (Run (translate M r) m vs (map (suspend M) cs)) w).
Proof.
  destruct r;cbn [takeStep proceed translate step].
  - destruct (stepOp _ _) as [[store values t]| |]; reflexivity.
  - destruct vs as [|v rest];[reflexivity|].
    destruct (alive _ _);[|reflexivity]. destruct (content v);try reflexivity.
    destruct b;reflexivity.
  - unfold guardStep. destruct (m x);try reflexivity.
    destruct (observe _ _) as [[v t]| |];try reflexivity.
    destruct (test _) as [[]|];reflexivity.
  - rewrite compiled_lookup. destruct (lookupName M name) as [f|];[|reflexivity].
    cbn [option_map parameters compileDef]. rewrite length_rev,alive_rev.
    destruct (_ && _);[destruct (forallb _ _)|];reflexivity.
  - reflexivity.
  - destruct vs as [|p [|q tail]];try reflexivity.
    unfold resume. destruct (alive _ _);[|reflexivity]. destruct cs as [|[store values k] cs];reflexivity.
Qed.
Theorem direct_step_correct M dt a :
  image M (directStep M dt a) = step (compile M) (advanceTime dt (image M a)).
Proof.
  destruct a as [[k m vs cs| | |] w];try reflexivity.
  cbn [directStep control memory]. rewrite event_step,next_correct. reflexivity.
Qed.
Theorem contexts_correct M ds a :
  image M (interpret M ds a) = scheduled (compile M) ds (image M a).
Proof.
  revert a. induction ds as [|d ds IHds];intro a;[reflexivity|].
  cbn [interpret scheduled]. rewrite IHds,direct_step_correct. reflexivity.
Qed.
Theorem direct_correct M id w ds :
  image M (direct M id w ds) = timed M id w ds.
Proof. unfold direct,timed. now rewrite contexts_correct,initial_correspondence. Qed.

(* Observations distinguish a checked fault, a normal answer, a live
   prefix, and an undefined transition. Equality includes exact faults
   and the entire world even when the current prefix is not terminal. *)
Inductive resultView :=
| Continuing | Succeeded (p:item) | Diagnosed (f:fault) | Wrong.
Definition directView a :=
  (match control a with Active _ _ _ _ => Continuing | Done p => Succeeded p
   | Error e => Diagnosed e | Undefined => Wrong end, memory a).
Definition codeView a :=
  (match pc a with Run _ _ _ _ => Continuing | Finished p => Succeeded p
   | Failed e => Diagnosed e | Stuck => Wrong end, shared a).
Theorem trace_agreement M id w ds :
  directView (direct M id w ds) = codeView (timed M id w ds).
Proof.
  rewrite <- direct_correct. unfold directView,codeView,image. cbn.
  destruct (control _);reflexivity.
Qed.
Theorem accepted_correspondence depth src :
  typeCheck depth src = true ->
  exists M, checkedProgram depth src = Some M /\
    forall w ds, let a := direct M 0 w ds in
       directView a = codeView (timed M 0 w ds) /\
       control a <> Undefined /\
       (forall p, control a = Done p -> content p = Unit) /\
       extends w (memory a).
Proof.
  intros E. destruct (typecheck_sound depth src E) as [M [F [_ S]]].
  exists M. split;[assumption|]. intros w ds a.
  split;[apply trace_agreement|]. specialize (S w ds).
  rewrite <- direct_correct in S. fold a in S.
  destruct S as [_ [N [R X]]]. split;[|split].
  - intro C. apply N. unfold image. now rewrite C.
  - intros p C. apply R. unfold image. now rewrite C.
  - exact X.
Qed.

Require Import Judgments Permissions StaticReads Scanning.
(* This theorem leaves the surface resolver, prefix analysis and budget
   analysis explicit in both directions. Only the resolved typing premise
   is discharged by the independent declarative judgment. *)
Definition resolvedAt depth src fs :=
  (exists ts, recognizeFile depth src = Some ts /\ resolve depth ts = Some fs) /\
  validModule fs /\ prefixOK (map lower fs) = true /\
  (forall f, In f fs -> budgetsOK (code f) = true).
Theorem resolution_exact depth src fs :
  loadModule depth src = Some fs <-> resolvedAt depth src fs.
Proof.
  rewrite load_equation. unfold resolvedAt.
  rewrite <- module_exact,<- (forallb_forall (fun f => budgetsOK (code f)) fs).
  destruct (recognizeFile _ _) as [ts|].
  - destruct (resolve depth ts) as [p|] eqn:R.
    + destruct (_ && _) eqn:G.
      * rewrite !andb_true_iff in G. split.
        -- inversion 1;subst. split;[eauto|tauto].
        -- intros [[u [E A]] _]. inversion E;subst. congruence.
      * split;[discriminate|]. intros [[u [E A]] T]. inversion E;subst.
        rewrite R in A. inversion A;subst. rewrite !andb_false_iff in G. intuition congruence.
    + split;[discriminate|]. intros [[u [E A]] _]. congruence.
  - split;[discriminate|]. intros [[u [E _]] _]. discriminate.
Qed.
Definition agreement depth src :=
  exists fs, resolvedAt depth src fs /\
    forall w ds, let M := map lower fs in let a := direct M 0 w ds in
      directView a = codeView (timed M 0 w ds) /\ control a <> Undefined /\
      (forall p, control a = Done p -> content p = Unit) /\ extends w (memory a).
Theorem checker_agreement depth src : typeCheck depth src = true <-> agreement depth src.
Proof.
  split.
  - intro E. destruct (accepted_correspondence depth src E) as [M [C A]].
    unfold checkedProgram in C. destruct (loadModule _ _) as [fs|] eqn:F;[|discriminate].
    inversion C;subst. exists fs. split;[now apply resolution_exact|exact A].
  - intros [fs [T _]]. apply resolution_exact in T.
    unfold typeCheck,acceptsModule. now rewrite T.
Qed.
