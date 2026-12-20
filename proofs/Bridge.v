(* Instantiate the previously conditional transfer theorem for the executable
   interval checker. Both evaluation and full stores are related, including
   on source programs that fail the checker. *)
From Coq Require Import List ZArith Bool Lia.
Require Import Kakoi.
Import ListNotations Source Intervals.
Set Implicit Arguments.
Open Scope Z_scope.

Definition lowerSlot (d : slot) :=
  D (identity d) integer (accepts (interval None (low d) (high d))) (canWrite d).
Definition lowerEnv (g : layout) : env := fun x => lowerSlot (g x).
Definition lowerMode d :=
  match modeOf d with
  | Require => Strict
  | Wrap => correct (wrap (low d) (high d))
  | Clamp => correct (clamp (low d) (high d))
  | Bounce => correct (bounce (low d) (high d))
  | Respawn k => correct (fun _ => k)
  end.
Fixpoint lowerExpr e :=
  match e with
  | Num z => Lit (I z) | Var x => Get x | Strip a => Base (lowerExpr a)
  | Plus a b => Bin Add (lowerExpr a) (lowerExpr b)
  | Minus a b => Bin Sub (lowerExpr a) (lowerExpr b)
  | Neg a => Bin Sub (Lit (I 0)) (lowerExpr a) end.
Fixpoint lowerCode (g : layout) (us : list assignment) :=
  match us with
  | [] => Halt
  | (x,e)::rest => Write x (lowerMode (g x)) (lowerExpr e) (lowerCode g rest) end.
Definition agree (m : memory) (s : store) := forall x, s x = full (I (m x)).
Lemma eval_agrees m s e : agree m s ->
  eval s (lowerExpr e) = ok (I (valueOf m e)).
Proof.
  intro H. induction e; cbn; try rewrite H; try rewrite IHe;
    try rewrite IHe1; try rewrite IHe2; reflexivity.
Qed.
Lemma lower_valid d z :
  valid (lowerSlot d) (I z) <-> within (low d) (high d) z.
Proof. apply (valid_interval None). Qed.
Lemma lower_finish d z : legal d ->
  finish (lowerSlot d) (lowerMode d) (I z) =
  match adjust d z with Some w => ok (I w) | None => stuck end.
Proof.
  intros [L R]. unfold finish, adjust, lowerMode.
  cbn [lowerSlot interval accepts].
  destruct ((low d <=? z) && (z <=? high d))%bool; [reflexivity|].
  destruct (modeOf d); [reflexivity|..]; cbn [correct].
  assert (B : within (low d) (high d) (wrap (low d) (high d) z)) by auto using wrap_range.
  2: assert (B : within (low d) (high d) (clamp (low d) (high d) z)) by auto using clamp_range.
  3: assert (B : within (low d) (high d) (bounce (low d) (high d) z)) by auto using bounce_range.
  4: rename R into B.
  all: unfold within in B; rewrite <- !Z.leb_le, <- Bool.andb_true_iff in B;
    rewrite B; reflexivity.
Qed.
Lemma in_integer a b v : range a b v -> integer v.
Proof. intros [z [-> _]]. exists z. auto. Qed.
Lemma sub_image a b c d v :
  image Sub (range a b) (range c d) v -> range (a-d) (b-c) v.
Proof.
  intros [x [y [[i [-> H]] [[j [-> K]] E]]]].
  inversion E. exists (i-j). unfold within in *. split; [reflexivity|lia].
Qed.
Lemma literal G K i : typing G K (Lit (I i)) None (range i i).
Proof.
  eapply TyWeaken; [apply TyInt|]. intros v ->. exists i.
  unfold within. split; [reflexivity|lia].
Qed.
Lemma expression_typed g K e : (forall x, K x = Live) ->
  forall t, infer g e = Some t ->
  typing (lowerEnv g) K (lowerExpr e) (tag t) (range (lower t) (upper t)).
Proof.
  intro U. induction e; intros t H; cbn in H; cbn [lowerExpr].
  - inversion H; subst. apply literal.
  - inversion H; subst. eapply TyWeaken; [apply TyGet; apply U|].
    intros v V. destruct (proj1 V) as [z ->]. exists z. split; [auto|].
    apply lower_valid. assumption.
  - destruct (infer g e) as [a|]; inversion H; subst.
    eapply TyBase. exact (IHe a eq_refl).
  - destruct (infer g e1) as [a|],(infer g e2) as [b|]; cbn in H; try discriminate.
    destruct (join (tag a) (tag b)) eqn:J; inversion H; subst.
    eapply TyWeaken.
    + eapply TyImage; [exact (IHe1 a eq_refl)|exact (IHe2 b eq_refl)|
        apply in_integer|apply in_integer|apply join_sound; exact J].
    + apply plus_image.
  - destruct (infer g e1) as [a|],(infer g e2) as [b|]; cbn in H; try discriminate.
    destruct (join (tag a) (tag b)) eqn:J; inversion H; subst.
    eapply TyWeaken.
    + eapply TyImage; [exact (IHe1 a eq_refl)|exact (IHe2 b eq_refl)|
        apply in_integer|apply in_integer|apply join_sound; exact J].
    + apply sub_image.
  - destruct (infer g e) as [a|]; inversion H; subst.
    eapply TyWeaken.
    + eapply TyImage; [apply literal|exact (IHe a eq_refl)|
        apply in_integer|apply in_integer|left; split; reflexivity].
    + apply sub_image.
Qed.


Lemma policy_sound d t : acceptsBounds d t = true ->
  admissible (lowerSlot d) (lowerMode d) (range (lower t) (upper t)).
Proof.
  unfold acceptsBounds, lowerMode. rewrite andb_true_iff. intros [_ H].
  destruct (modeOf d).
  { rewrite andb_true_iff, !Z.leb_le in H. destruct H as [A B].
    exact (strict_range None A B). }
  all: split; [apply in_integer|].
  all: intros v w [i [-> _]] _ E; inversion E; eexists; reflexivity.
Qed.
Lemma code_typed g us L : check g us = true -> forall K, (forall x, K x = Live) ->
  checks (lowerEnv g) L K (lowerCode g us).
Proof.
  induction us as [|[x e] us IH]; intros C K U; [constructor|].
  cbn [check forallb] in C. apply andb_true_iff in C. destruct C as [F R].
  unfold checkOne in F. cbn [fst snd] in F.
  destruct (infer g e) as [t|] eqn:T; try discriminate.
  pose proof (policy_sound _ _ F) as A. unfold acceptsBounds in F.
  rewrite !andb_true_iff in F. destruct F as [[M N] _]. apply CWrite.
  - right. split; [right; apply U|exact M].
  - eapply TyCast; [eapply expression_typed; eauto|apply names_sound; exact N|exact A].
  - apply IH; [exact R|]. intro y. unfold update. destruct Nat.eq_dec; auto.
Qed.

Definition programState := (memory * list assignment)%type.
Inductive step (g : layout) : programState -> programState -> Prop :=
| AssignStep m m' u us : execute g m u = Some m' ->
    step g (m,u::us) (m',us).
Definition bad (g : layout) (r : programState) :=
  match snd r with [] => False | u::_ => execute g (fst r) u = None end.
Definition relatedTo g (r : programState) q :=
  agree (fst r) (mem q) /\ control q = lowerCode g (snd r).
Definition noJumps : blocks := fun _ => Halt.
Definition sigs : signatures := fun _ _ => Live.

Lemma simulate g : organized g ->
  forall a b q, relatedTo g a q -> step g a b ->
    exists r, reaches (lowerEnv g) noJumps q r /\ relatedTo g b r.
Proof.
  intros [O _] a b [s bank c] [A B] H. destruct H as [m m' [x e] us E].
  cbn in A,B. subst c. unfold execute in E. cbn in E.
  destruct (adjust (g x) (valueOf m e)) as [z|] eqn:F; inversion E; subst.
  exists (cfg (update s x (full (I z))) bank (lowerCode g us)). split.
  - eapply More with (now:=0%nat); [constructor|].
    cbn [next eval lowerEnv]. rewrite (eval_agrees e A). cbn [bind].
    rewrite (lower_finish _ (O x)), F. reflexivity.
  - split; [|reflexivity]. intro y. cbn. unfold update.
    destruct Nat.eq_dec; [reflexivity|apply A].
Qed.
Lemma reflect_error g : organized g -> forall a q,
  relatedTo g a q -> bad g a -> exists t, next (lowerEnv g) noJumps t q = Some stuck.
Proof.
  intros [O _] [m [|[x e] us]] [s bank c] [A B] E; [contradiction|].
  cbn in A,B. subst c. unfold bad in E. cbn in E. unfold execute in E. cbn in E.
  exists 0%nat. cbn [next eval lowerEnv]. rewrite (eval_agrees e A). cbn [bind].
  rewrite (lower_finish _ (O x)).
  destruct (adjust (g x) (valueOf m e)); [discriminate|reflexivity].
Qed.
Theorem checker_to_machine g m us t :
  organized g -> invariant g m -> check g us = true ->
  sourceReach (step g) (m,us) t -> ~ bad g t.
Proof.
  intros O V C R.
  assert (Link : linked (lowerEnv g) sigs noJumps) by (intro pc; constructor).
  eapply (@transfer programState (step g) (bad g) (lowerEnv g) sigs noJumps
    (relatedTo g) Link (simulate O) (reflect_error O) (m,us)
    (cfg (fun x => full (I (m x))) (fun _ => 0%nat) (lowerCode g us)) t).
  - split; [intro|]; reflexivity.
  - exists (fun _ => Live). split.
    + intro x. apply lower_valid. apply V.
    + apply code_typed; auto.
  - exact R.
Qed.

