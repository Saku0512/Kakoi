(* Negative judgments at the same source boundary as sourceDerivation.
   Each rule requires all previous stages to have succeeded. In particular
   a budget error cannot be attributed to a module rejected by typing. *)
From Coq Require Import List String Bool.
Require Import Kakoi Domains Scanning ModuleCheck Judgments Schema SourceTypes
  Values Verdicts Expressions Declarations Permissions Contracts StaticReads
  Modules Correspondence Diagnostics GrammarLaws CreditLaws DeclarationLaws SourceLaws.
Import ListNotations.
Open Scope list_scope.
Open Scope string_scope.
Open Scope nat_scope.
Definition blank r := Issue r [] "" None None.
Definition entry m := exists f, callee m 0 = Some f /\ params f = [] /\ resultTy f = Nothing.
Lemma entry_classification m :
  (entry m /\ invalidModule m = InvalidFlow) \/ (~entry m /\ invalidModule m = InvalidEntry).
Proof.
  unfold entry,invalidModule. destruct (callee m 0) as [f|].
  - destruct (params f) eqn:P, (resultTy f) eqn:T;
      try solve [right;split;[intros [g [H [A B]]];injection H as H;subst;congruence|reflexivity]].
    left. split;[exists f;auto|reflexivity].
  - right. split;[intros [? [H _]];discriminate|auto].
Qed.
Definition returnsOK hs fs := forall f, In f fs -> returnsFunded hs fs (code f).
Definition staticCredits fs := ~entryDenial (map lower fs) /\ forall f, In f fs -> funded (code f).
Lemma credits_iff fs :
  prefixOK (map lower fs) && forallb (fun f => budgetsOK (code f)) fs = true <-> staticCredits fs.
Proof.
  unfold staticCredits. rewrite andb_true_iff,prefix_exact,forallb_forall.
  setoid_rewrite funded_exact. reflexivity.
Qed.
Inductive failedChecks fs : diagnostic -> Prop :=
| MissingEntry : ~entry fs -> failedChecks fs (blank InvalidEntry)
| FlowError : entry fs -> ~validModule fs -> failedChecks fs (blank InvalidFlow)
| CreditError : validModule fs -> ~staticCredits fs -> failedChecks fs (blank DeniedAccess).
Definition afterTyping fs :=
  if checkModule fs then
    if prefixOK (map lower fs) && forallb (fun f => budgetsOK (code f)) fs
      then Accepted fs else refusal DeniedAccess
  else refusal (invalidModule fs).
Lemma typed_failure fs e : afterTyping fs = Rejected e <-> failedChecks fs e.
Proof.
  unfold afterTyping. split.
  - destruct (checkModule fs) eqn:T.
    + destruct (_ && _) eqn:P;inversion 1;subst. constructor;[apply module_exact,T|].
      intros Z. apply credits_iff in Z. congruence.
    + inversion 1;subst. destruct (entry_classification fs) as [[I E]|[I E]];rewrite E.
      * constructor;auto. intro V. apply module_exact in V. congruence.
      * now constructor.
  - inversion 1;subst.
    + destruct (entry_classification fs) as [[I E]|[I E]];[contradiction|].
      rewrite E. destruct (checkModule fs) eqn:T;[|reflexivity].
      apply module_exact in T as [_ [_ V]]. contradiction.
    + destruct (entry_classification fs) as [[I E]|[I E]];[|contradiction].
      rewrite E. destruct (checkModule fs) eqn:T;[apply module_exact in T;contradiction|reflexivity].
    + rewrite (proj2 (module_exact _) H0). destruct (_ && _) eqn:G;[apply credits_iff in G;contradiction|reflexivity].
Qed.

Inductive bodyFailure n ds hs : diagnostic -> Prop :=
| FirstFailed prefix name h tail earlier problem :
    hs = (prefix ++ (name,h)::tail)%list ->
    procedureList n ds hs prefix earlier ->
    functionOf n ds hs h = Rejected problem ->
    bodyFailure n ds hs (primaryFailure n ds hs (pushSite (FunctionSite name) problem))
| FailedTransfer fs : procedureList n ds hs hs fs -> ~returnsOK hs fs ->
    bodyFailure n ds hs (blank DeniedAccess)
| InvalidProgram fs e : procedureList n ds hs hs fs -> returnsOK hs fs ->
    failedChecks fs e -> bodyFailure n ds hs e.
Definition inspectBodies n ds hs :=
  match functions n ds hs hs with
  | Rejected e => Rejected (primaryFailure n ds hs e)
  | Accepted fs => if contracts hs fs then afterTyping fs else refusal DeniedAccess end.
Theorem bodies_fail n ds hs e :
  inspectBodies n ds hs = Rejected e <-> bodyFailure n ds hs e.
Proof.
  unfold inspectBodies. split.
  - destruct (functions _ _ _ _) as [fs|problem] eqn:F.
    + apply procedures_exact in F. destruct (contracts _ _) eqn:K.
      * intro G. eapply InvalidProgram;[exact F|exact (proj1 (contracts_exact hs fs) K)|apply typed_failure,G].
      * inversion 1;subst. eapply FailedTransfer;[exact F|].
        unfold returnsOK. intro J. apply contracts_exact in J. congruence.
    + inversion 1;subst. apply first_function_failure in F.
      destruct F as [p [x [h [t [ps [d [R [A [B ->]]]]]]]]]. eapply FirstFailed;eauto.
  - intros F. destruct F as [p x h t ps d R A B|fs A B|fs e A B C].
    + assert (F:functions n ds hs hs = Rejected (pushSite (FunctionSite x) d)).
      { apply first_function_failure. exists p,x,h,t,ps,d. auto. }
      now rewrite F.
    + apply procedures_exact in A. rewrite A. destruct (contracts hs fs) eqn:E;[|reflexivity].
      exfalso. exact (B (proj1 (contracts_exact hs fs) E)).
    + apply procedures_exact in A. unfold returnsOK in B. apply contracts_exact in B.
      rewrite A,B. apply typed_failure,C.
Qed.

Inductive rejectedAt n s : diagnostic -> Prop :=
| NoTokens : (forall ts, ~tokensOf s ts) -> rejectedAt n s (blank ScanFailure)
| NoParse ts : tokensOf s ts -> ~grammarAt n ts -> rejectedAt n s (blank (SyntaxOrDepth n))
| NoDeclarations ts : tokensOf s ts -> grammarAt n ts ->
    (forall ds hs, ~declarationsAt n ts ds hs) -> rejectedAt n s (blank BadDeclaration)
| InBodies ts ds hs d : tokensOf s ts -> grammarAt n ts ->
    declarationsAt n ts ds hs -> bodyFailure n ds hs d -> rejectedAt n s (protect ts d).

Definition maskResult {A} ts (r:diagnosed A) :=
  match r with Accepted a => Accepted a | Rejected e => Rejected (protect ts e) end.
Lemma inspection_stages n s :
  inspect n s =
  match scanFile s with
  | None => refusal ScanFailure
  | Some ts => match recognizeFile n s with
    | None => refusal (SyntaxOrDepth n)
    | Some toks => match Declarations.collect n toks with
      | None => refusal BadDeclaration
      | Some (ds,hs) => maskResult toks (inspectBodies n ds hs) end end end.
Proof.
  unfold inspect,recognizeFile,resolveDetailed,inspectBodies,afterTyping.
  destruct (scanFile s) as [ts|];[|reflexivity]. destruct (Recognition.accepts _ _ _ _);[|reflexivity].
  destruct (Declarations.collect n ts) as [[ds hs]|];[|unfold protect;destruct (hasRestrictions ts);reflexivity].
  cbn [demand]. destruct (functions n ds hs hs) as [fs|];[|reflexivity].
  destruct (contracts hs fs), (checkModule fs), (prefixOK (map lower fs) && forallb (fun f => budgetsOK (code f)) fs);
    unfold maskResult,refusal,protect;destruct (hasRestrictions ts);reflexivity.
Qed.
Theorem failure_derivation_exact n s e :
  inspect n s = Rejected e <-> rejectedAt n s e.
Proof.
  rewrite inspection_stages. split.
  - destruct (scanFile s) as [ts|] eqn:W.
    + destruct (recognizeFile n s) as [t|] eqn:G.
      * apply recognize_exact in G as [T B].
        destruct (Declarations.collect n t) as [[ds hs]|] eqn:D.
        -- destruct (inspectBodies n ds hs) as [fs|d] eqn:R;inversion 1;subst.
           eapply InBodies;[exact T|exact B|apply declarations_exact,D|apply bodies_fail,R].
        -- inversion 1;subst. eapply NoDeclarations;[exact T|exact B|].
           intros ds hs A. apply declarations_exact in A. congruence.
      * inversion 1;subst. apply scan_exact in W. eapply NoParse;[exact W|].
        intro B. pose proof (proj2 (recognize_exact n s ts) (conj W B)). congruence.
    + inversion 1;subst. constructor. intros ts A. apply scan_exact in A. congruence.
  - intros H. destruct H as [A|ts T B|ts T B C|ts ds hs d T B D F].
    + destruct (scanFile s) eqn:W;[exfalso;eapply A;apply scan_exact,W|reflexivity].
    + apply scan_exact in T. rewrite T. destruct (recognizeFile n s) as [u|] eqn:G;[|reflexivity].
      apply recognize_exact in G as [U A]. apply scan_exact in U. assert (ts=u) by congruence. subst;contradiction.
    + rewrite (proj2 (scan_exact s ts) T),(proj2 (recognize_exact n s ts) (conj T B)).
      destruct (Declarations.collect n ts) as [[ds hs]|] eqn:D;[|reflexivity].
      exfalso. eapply C. apply declarations_exact,D.
    + apply declarations_exact in D. apply bodies_fail in F.
      now rewrite (proj2 (scan_exact s ts) T),(proj2 (recognize_exact n s ts) (conj T B)),D,F.
Qed.
Theorem diagnostic_iff s e : explain s = Some e <-> rejectedAt (inputBudget s) s e.
Proof.
  unfold explain,checkFileDetailed. rewrite <- failure_derivation_exact.
  destruct (inspect _ _);cbn;intuition congruence.
Qed.
