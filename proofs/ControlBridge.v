From Coq Require Import List Arith Bool Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Direct
  Correspondence DraftEffects DraftControl EffectBridge.
Import ListNotations.
Definition atTime w := current item limitsOf (instant w).
Lemma live_iff w p : alive w p = true <-> atTime w p.
Proof. apply clock_exact. Qed.
Lemma all_live w ps : forallb (alive w) ps = true <-> Forall (atTime w) ps.
Proof. rewrite forallb_forall,Forall_forall. split;intros H p P; apply live_iff;auto. Qed.

Definition entryView w arity count (vs:stack) : entryDecision item :=
  if Nat.eqb count arity && (count <=? length vs) then
    let args := rev (firstn count vs) in
    if forallb (alive w) args then EnterBody args (skipn count vs) else LateArgument
  else MalformedCall.
Lemma actual_split (xs ys:stack) :
  rev (firstn (length xs) (rev xs ++ ys)) = xs /\ skipn (length xs) (rev xs ++ ys) = ys.
Proof.
  rewrite firstn_app,skipn_app,length_rev,Nat.sub_diag. cbn. rewrite app_nil_r.
  replace (length xs) with (length (rev xs)) by apply length_rev.
  now rewrite firstn_all,skipn_all,rev_involutive.
Qed.
Theorem enter_exact w a n vs d :
  entryView w a n vs = d <-> entering item limitsOf (instant w) a n vs d.
Proof.
  split.
  - intro H. subst. unfold entryView.
    destruct (_ && _) eqn:B;[apply andb_true_iff in B as [A N]|].
    + apply Nat.eqb_eq in A. apply Nat.leb_le in N.
      assert (L: length (rev (firstn n vs)) = n) by (rewrite length_rev,length_firstn;lia).
      assert (J: vs = rev (rev (firstn n vs)) ++ skipn n vs) by
        (rewrite rev_involutive,firstn_skipn;reflexivity).
      destruct (forallb _ _) eqn:F.
      * constructor;auto. now apply all_live.
      * eapply DispatchLate;[symmetry;exact A|exact L|exact J|]. intro P. apply (proj2 (all_live w _)) in P. congruence.
    + constructor. rewrite andb_false_iff,Nat.eqb_neq,Nat.leb_gt in B. lia.
  - intro H. inversion H;subst;unfold entryView.
    + rewrite Nat.eqb_refl,length_app,length_rev. rewrite (proj2 (Nat.leb_le _ _) (Nat.le_add_r _ _)).
      destruct (actual_split args saved) as [E S]. rewrite E,S.
      match goal with X : Forall _ _ |- _ => apply (proj2 (all_live w _)) in X;now rewrite X end.
    + rewrite Nat.eqb_refl,length_app,length_rev. rewrite (proj2 (Nat.leb_le _ _) (Nat.le_add_r _ _)).
      destruct (actual_split args saved) as [E S]. rewrite E,S.
      destruct (forallb _ _) eqn:F;[apply all_live in F;exfalso;auto|reflexivity].
    + destruct (_ && _) eqn:B;[|reflexivity].
      rewrite andb_true_iff,Nat.eqb_eq,Nat.leb_le in B. lia.
Qed.

Definition startBody f m k cs w (d:entryDecision item) :=
  State (match d with
    | EnterBody args saved => Active [Execute (implementation f)] (bindParameters args)
                          [] (Caller m saved k::cs)
    | LateArgument => Error DeadlineReached
    | MalformedCall => Undefined end) w.
Theorem dispatch_exact M id n k m vs cs w f final :
  lookupName M id = Some f ->
  (takeStep M (Dispatch id n k) m vs cs w = final <->
    exists d, entering item limitsOf (instant w) (length (inputs f)) n vs d /\
              startBody f m k cs w d = final).
Proof.
  intro H. assert (E: takeStep M (Dispatch id n k) m vs cs w =
    startBody f m k cs w (entryView w (length (inputs f)) n vs)).
  { cbn [takeStep]. rewrite H. unfold entryView. destruct (_ && _);
      [destruct (forallb _ _)|]; reflexivity. }
  rewrite E. setoid_rewrite <- enter_exact. split.
  - intro A. eexists. split;[reflexivity|exact A].
  - intros [d [<- A]]. exact A.
Qed.
Definition continuation := (Runtime.locals * work)%type.
Definition packFrame c := ((env c,resumeAt c),operands c).
Definition unpackFrame (p:continuation*stack) := Caller (fst (fst p)) (snd p) (snd (fst p)).
Lemma frames_restore cs : map unpackFrame (map packFrame cs) = cs.
Proof. induction cs as [|[m vs k] cs IH];[reflexivity|]. cbn [map]. now rewrite IH. Qed.
Definition exitView w (vs:stack) (fs:list (continuation*stack)) : exitDecision item continuation :=
  match vs with
  | [p] => if alive w p then
      match fs with [] => Finish p | (c,tail)::cs => Restore c (p::tail) cs end
    else LateResult
  | _ => MalformedResult end.
Theorem exit_exact w vs fs d :
  exitView w vs fs = d <-> exiting item limitsOf (instant w) continuation vs fs d.
Proof.
  split.
  - intros <-. destruct vs as [|p [|q vs]];cbn [exitView];try solve [constructor;cbn;lia].
    destruct (alive w p) eqn:E.
    + apply live_iff in E. destruct fs as [|[c tail] cs];constructor;auto.
    + eapply ReturnLate;[reflexivity|]. intro L. apply (proj2 (live_iff w _)) in L. congruence.
  - intro H. inversion H;subst;cbn [exitView].
    + now rewrite (proj2 (live_iff w p)) by assumption.
    + now rewrite (proj2 (live_iff w p)) by assumption.
    + destruct (alive _ _) eqn:E;[apply live_iff in E;exfalso;auto|reflexivity].
    + destruct vs as [|p [|q vs]];cbn in *;congruence.
Qed.
Definition resumeBody w (d:exitDecision item continuation) :=
  State (match d with
    | Finish v => Done v
    | Restore (m,k) vs cs => Active k m vs (map unpackFrame cs)
    | LateResult => Error DeadlineReached
    | MalformedResult => Undefined end) w.
Theorem return_exact M m vs cs w final :
  takeStep M Leave m vs cs w = final <->
    exists d, exiting item limitsOf (instant w) continuation vs (map packFrame cs) d /\
              resumeBody w d = final.
Proof.
  assert (E: takeStep M Leave m vs cs w = resumeBody w (exitView w vs (map packFrame cs))).
  { destruct vs as [|p [|q vs]];try reflexivity. cbn [takeStep proceed exitView].
    destruct (alive w p);[|reflexivity]. destruct cs as [|[store saved k] cs];[reflexivity|].
    cbn [map packFrame env operands resumeAt resumeBody]. unfold resumeBody. now rewrite frames_restore. }
  rewrite E. setoid_rewrite <- exit_exact. split.
  - intro A. eexists. split;[reflexivity|exact A].
  - intros [d [<- A]]. exact A.
Qed.
