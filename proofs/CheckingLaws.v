From Coq Require Import List String Bool Arith ZArith Lia.
Require Import Kakoi Scanning Escapes Located ModuleCheck Judgments Schema Verdicts
  SourceTypes Declarations Modules Permissions Diagnostics SourceLaws FailureLaws
  GrammarLaws CreditLaws Correspondence DraftOrder Checking.
Import ListNotations.
Open Scope list_scope.
Open Scope nat_scope.

Example invalid_correction_argument_span :
  match check03 Executable core None
    ("type Money is int[0..10000]{underflow=>0;overflow=>value/2;} ;fn main(){print(Money(30000));}"%string) with
  | Refused _ span => span
  | _ => (0,0)
  end = (84,89).
Proof. vm_compute. reflexivity. Qed.

Example array_index_public_diagnostic :
  match check03 Executable core None
    ("fn main(){let a:array<int>=[1,2];print(a[2]);}"%string) with
  | Refused d span => (cause d,span)
  | _ => (InvalidOperation,(0,0))
  end = (ConstraintViolation,(40,41)).
Proof. vm_compute. reflexivity. Qed.

Definition admittedInput s cfg limit ts :=
  tokensOf s ts /\ grammarAt (inputBudget s) ts /\ firstDisabled cfg None ts = None /\
  overBudget (inputBudget s) ts limit = None.
Lemma admitted_input s cfg limit ts :
  admittedInput s cfg limit ts <->
  recognizeFile (inputBudget s) s = Some ts /\ firstDisabled cfg None ts = None /\
  overBudget (inputBudget s) ts limit = None.
Proof. unfold admittedInput. rewrite recognize_exact. tauto. Qed.
Lemma reported_failure s ts d :
  (forall fs, report s ts d <> Ready fs) /\ report s ts d <> CheckedFragment.
Proof. unfold report. destruct (cause (selectIssue s ts d));split;discriminate. Qed.
Theorem executable_exact s cfg limit fs :
  check03 Executable cfg limit s = Ready fs <->
  (exists ts, admittedInput s cfg limit ts) /\ sourceDerivation (inputBudget s) s fs.
Proof.
  unfold check03. setoid_rewrite admitted_input. rewrite <- source_derivation_exact.
  destruct (recognizeFile _ _) as [ts|];[|destruct (scanFile _);try destruct (scalars s);split;try discriminate;intros [[? [E _]] _];discriminate].
  destruct (firstDisabled _ _ _) eqn:D.
  - split;[discriminate|intros [[? [E [F _]]] _];inversion E;subst;congruence].
  - destruct (overBudget _ _ _) as [[[r c] n]|] eqn:B.
    + split;[discriminate|intros [[? [E [_ F]]] _];inversion E;subst;congruence].
    + cbn [classify]. destruct (inspect _ _) as [gs|d].
      * split;[intro H;inversion H;subst;split;[exists ts;auto|auto]|intros [_ H];congruence].
      * split;[intros H;exfalso;exact (proj1 (reported_failure s ts d) fs H)|intros [_ H];discriminate].
Qed.
Corollary any_ready_safe s cfg limit fs :
  check03 Executable cfg limit s = Ready fs ->
  checkedProgram (inputBudget s) s = Some (map lower fs) /\
  safeExecution (map lower fs) /\ agreement (inputBudget s) s.
Proof. rewrite executable_exact. intros [_ D]. now apply derives_safe. Qed.

Definition fragmentDerivation n ts :=
  exists fs, collectedProcedures n ts fs /\ NoDup (map ident fs) /\
    (forall f, In f fs -> validBody fs f (start f) [] None (code f)) /\
    (forall f, In f fs -> funded (code f)).
Theorem fragment_exact n ts :
  inspectFragment n ts = Accepted tt <-> fragmentDerivation n ts.
Proof.
  unfold inspectFragment,fragmentDerivation,fragmentOK.
  setoid_rewrite <- collected_exact. unfold resolve,checkBody.
  setoid_rewrite <- unique_exact. setoid_rewrite <- body_exact.
  setoid_rewrite <- funded_exact.
  destruct (resolveDetailed _ _) as [gs|d];cbn [projectResult].
  - setoid_rewrite <- forallb_forall.
    destruct (unique _ && forallb _ _) eqn:B.
    + rewrite andb_true_iff in B. destruct (forallb (fun f => budgetsOK (code f)) gs) eqn:F.
      * split;[intro;exists gs;intuition|auto].
      * split;[discriminate|intros [? [E [_ [_ H]]]];inversion E;subst;congruence].
    + split;[discriminate|intros [? [E [A [C _]]]];inversion E;subst].
      rewrite A,C in B. discriminate.
  - split;[discriminate|intros [? [E _]];discriminate].
Qed.
Theorem fragment_input_exact s cfg limit :
  check03 Fragment cfg limit s = CheckedFragment <->
  exists ts, admittedInput s cfg limit ts /\ fragmentDerivation (inputBudget s) ts.
Proof.
  unfold check03. setoid_rewrite admitted_input. setoid_rewrite <- fragment_exact.
  destruct (recognizeFile _ _) as [ts|];[|destruct (scanFile _);try destruct (scalars s);split;try discriminate;intros [? [[E _] _]];discriminate].
  destruct (firstDisabled _ _ _) eqn:D.
  - split;[discriminate|intros [? [[E [F _]] _]];inversion E;subst;congruence].
  - destruct (overBudget _ _ _) as [[[r c] n]|] eqn:B.
    + split;[discriminate|intros [? [[E [_ F]] _]];inversion E;subst;congruence].
    + cbn [classify]. destruct (inspectFragment _ _) as [[]|d] eqn:F.
      * split;[intro;exists ts;auto|auto].
      * split;[exact (fun H => False_rect _ (proj2 (reported_failure s ts d) H))|].
        intros [? [[E _] K]]. inversion E;subst;congruence.
Qed.
Lemma all_enabled ts prev : firstDisabled allFeatures prev ts = None.
Proof.
  revert prev. induction ts as [|t ts IH];auto. intro prev.
  assert (E:disabled allFeatures prev t ts = false).
  { unfold disabled. destruct t;try reflexivity;
      repeat match goal with |- context [match ?a with _ => _ end] => destruct a end;reflexivity. }
  cbn [firstDisabled]. rewrite E;auto.
Qed.
Theorem default_exact s fs : checkProgram s = Ready fs <-> sourceDerivation (inputBudget s) s fs.
Proof.
  unfold checkProgram. rewrite executable_exact. split;[tauto|].
  intro H. split;[|assumption]. destruct H as [[ts [A [B C]]] _].
  exists ts. unfold admittedInput. rewrite all_enabled. auto.
Qed.

Lemma compare_exact xs ys : keyLe xs ys = true <-> precedes xs ys.
Proof.
  revert ys. induction xs as [|x xs IH];intros [|y ys];cbn [keyLe];
    try solve [split;[intro;apply First|auto]].
  - split;[discriminate|inversion 1].
  - destruct (Z.eqb x y) eqn:E.
    + apply Z.eqb_eq in E;subst. rewrite IH. split;[apply Same|inversion 1;subst;auto;lia].
    + apply Z.eqb_neq in E. rewrite Z.ltb_lt.
      split;[apply Lower|inversion 1;subst;auto;lia].
Qed.
Lemma compare_reverse xs ys : keyLe xs ys = false -> precedes ys xs.
Proof.
  revert ys. induction xs as [|x xs IH];intros [|y ys];cbn [keyLe];try discriminate.
  - intro. apply First.
  - destruct (Z.eqb x y) eqn:E.
    + apply Z.eqb_eq in E;subst. intro F. apply Same,IH,F.
    + apply Z.eqb_neq in E. rewrite Z.ltb_ge. intro F. apply Lower;lia.
Qed.
Theorem selected_key {A} (key:A -> list Z) xs e :
  primaryKey key (xs++[e]) (key (fold_right (choose key) e xs)).
Proof.
  induction xs as [|x xs IH].
  - split;[now left|]. intros a [<-|[]]. apply key_refl.
  - cbn [List.app fold_right]. remember (fold_right (choose key) e xs) as b in *.
    destruct IH as [I H]. unfold choose.
    destruct (keyLe (key x) (key b)) eqn:C.
    + apply compare_exact in C. split;[now left|].
      intros a [<-|L];[apply key_refl|eapply key_trans;[exact C|apply H,L]].
    + split;[now right|]. intros a [<-|L];[apply compare_reverse,C|apply H,L].
Qed.
Theorem selected_key_exact s ts ds hs e k :
  Declarations.collect (inputBudget s) ts = Some (ds,hs) ->
  diagnosticKey s ts (selectIssue s ts e) = k <->
  primaryKey (diagnosticKey s ts) (map (protect ts) (candidates (inputBudget s) ds hs) ++ [e]) k.
Proof.
  intro C. unfold selectIssue. rewrite C. split.
  - intros <-. apply selected_key.
  - apply unique_key,selected_key.
Qed.

(* When registration fails there is no procedure environment. The
   fallback is used only if no specific declaration failure was found. *)
Theorem registration_key_exact s ts e first rest k :
  Declarations.collect (inputBudget s) ts = None ->
  registrationFailures ts = first::rest ->
  diagnosticKey s ts (selectIssue s ts e) = k <->
  primaryKey (diagnosticKey s ts) (rest ++ [first]) k.
Proof.
  intros C R. unfold selectIssue. rewrite C,R. split.
  - intros <-. apply selected_key.
  - apply unique_key,selected_key.
Qed.

Lemma no_large_loop ds cap ts :
  largeLoop ds cap ts = None <->
  forall prefix suffix n, ts = prefix++suffix -> loopSize ds suffix = Some n -> (n <= cap)%Z.
Proof.
  induction ts as [|t ts IH].
  - split;[|auto]. intros _ [|u l] suffix n H;cbn in H;[subst suffix;discriminate|discriminate].
  - cbn [largeLoop].
    destruct (loopSize ds (t::ts)) as [size|] eqn:S.
    + destruct (cap <? size)%Z eqn:E.
      * apply Z.ltb_lt in E. split;[discriminate|]. intro H.
        specialize (H [] (t::ts) size eq_refl S). lia.
      * apply Z.ltb_ge in E. rewrite IH. split.
        -- intros H [|u l] suffix n A B;cbn [List.app] in A.
           ++ subst suffix. rewrite S in B;inversion B;lia.
           ++ inversion A;subst. eapply H;eauto.
        -- intros H l r n A B. apply (H (t::l) r n);simpl;congruence.
    + rewrite IH. split.
      * intros H [|u l] suffix n A B;cbn [List.app] in A;[subst suffix;congruence|inversion A;subst;eapply H;eauto].
      * intros H l r n A B. apply (H (t::l) r n);simpl;congruence.
Qed.

(* Every negative executable result after recognition, configuration and
   rank admission comes from an actual failed derivation and conversely.
   The projection includes presentation and redaction, which need not be
   injective on underlying failures. *)
Theorem executable_failure_exact s cfg limit ts result :
  admittedInput s cfg limit ts ->
  (forall fs, result <> Ready fs) ->
  (check03 Executable cfg limit s = result <->
   exists e, rejectedAt (inputBudget s) s e /\ report s ts e = result).
Proof.
  rewrite admitted_input. intros [R [D B]] N.
  unfold check03. rewrite R,D,B. cbn [classify].
  setoid_rewrite <- failure_derivation_exact.
  destruct (inspect _ _) as [fs|d].
  - split;[intro H;symmetry in H;contradiction (N fs H)|intros [? [H _]];discriminate].
  - split;[intro H;exists d;auto|intros [e [H G]];inversion H;subst;auto].
Qed.
Theorem budget_interrupt s m cfg cap ts r k :
  recognizeFile (inputBudget s) s = Some ts ->
  firstDisabled cfg None ts = None ->
  overBudget (inputBudget s) ts (Some cap) = Some (r,cap,k) ->
  check03 m cfg (Some cap) s =
    Incomplete ResourceLimit (coordinatesOf s r) (Some cap) (Some k).
Proof. intros H D B. unfold check03. now rewrite H,D,B. Qed.
