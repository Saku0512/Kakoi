(* Source order, scope threading and the first failing statement.
   A single statement and its nested callback are parameters of the
   sequencing rules. Declaration and expression internals are shared. *)
From Coq Require Import List String Bool Arith.
Require Import Kakoi Domains Scanning ModuleCheck Judgments Schema SourceTypes
  Values Verdicts Expressions Declarations Permissions Contracts StaticReads
  Modules Correspondence Diagnostics GrammarLaws CreditLaws DeclarationLaws.
Import ListNotations.
Open Scope nat_scope.
Open Scope list_scope.

Section Blocks.
Variables (ds:types) (hs:headers) (out:desc).
Definition oneStep n :=
  nextStatement (S n) ds hs out (buildBlock n ds hs out 1).
Inductive sequenceAt : nat -> nat -> scopes -> layout -> tokens -> diagnosed fragment -> Prop :=
| DoneHere n p env d : sequenceAt n p env d [] (Accepted (finished env d))
| NoDepth p env d t ts : sequenceAt 0 p env d (t::ts) (refusal DepthLimit)
| ErrorHere n p env d t ts e :
    oneStep n env d (t::ts) = Rejected e ->
    sequenceAt (S n) p env d (t::ts) (Rejected (pushSite (StatementSite p) e))
| ErrorLater n p env d t ts a env' rest e :
    oneStep n env d (t::ts) = Accepted (a,env',rest) ->
    sequenceAt n (S p) env' (allocated a) rest (Rejected e) ->
    sequenceAt (S n) p env d (t::ts)
      (onAlternatives (buildBlock n ds hs out (S p)) a env' rest e)
| SequenceOK n p env d t ts a env' rest b :
    oneStep n env d (t::ts) = Accepted (a,env',rest) ->
    sequenceAt n (S p) env' (allocated a) rest (Accepted b) ->
    sequenceAt (S n) p env d (t::ts) (Accepted (followed a b)).
Lemma sequence_result n p env d ts r :
  sequenceAt n p env d ts r -> buildBlock n ds hs out p env d ts = r.
Proof.
  induction 1;unfold oneStep in *;cbn [buildBlock];try reflexivity.
  - destruct n;reflexivity.
  - now rewrite H.
  - rewrite H. cbn [withinSite]. now rewrite IHsequenceAt.
  - rewrite H. cbn [withinSite]. now rewrite IHsequenceAt.
Qed.
Theorem sequence_exact n p env d ts r :
  buildBlock n ds hs out p env d ts = r <-> sequenceAt n p env d ts r.
Proof.
  split;[|apply sequence_result]. intros <-. revert p env d ts.
  induction n as [|n IH];intros p env d [|t ts];try constructor;cbn [buildBlock].
  fold (oneStep n). destruct (oneStep _ _ _ _) as [[[a env'] rest]|e] eqn:E.
  - cbn [withinSite]. specialize (IH (S p) env' (allocated a) rest).
    destruct (buildBlock n _ _ _ _ _ _ _);[eapply SequenceOK|eapply ErrorLater];eauto.
  - now apply ErrorHere.
Qed.
End Blocks.
Definition argumentsOf h := map (fun p => kind (snd p)) (formals h).
Definition sourceProcedure n ds hs h f :=
  exists b,
    sequenceAt ds hs (returns h) n 1 [parameterScope (formals h)]
      (map (fun t => (t,false)) (argumentsOf h)) (sourceBody h) (Accepted b) /\
    (falls b = false \/ kind (returns h) = Nothing) /\
    inputsFunded h (emit b (ExitWith (Lit Nothing Unit))) = true /\
    f = ProcDef (numberOf h) (argumentsOf h) (kind (returns h))
      (skipn (List.length (argumentsOf h)) (allocated b)) (emit b (ExitWith (Lit Nothing Unit))).
Theorem procedure_exact n ds hs h f :
  functionOf n ds hs h = Accepted f <-> sourceProcedure n ds hs h f.
Proof.
  unfold functionOf,sourceProcedure,argumentsOf. cbv zeta.
  setoid_rewrite <- sequence_exact.
  destruct (buildBlock _ _ _ _ _ _ _ _) as [b|e].
  - split.
    + destruct (falls b) eqn:F, (sameTy (kind (returns h)) Nothing) as [T|T];
        cbn [negb orb];try discriminate;
        destruct (inputsFunded _ _) eqn:P;inversion 1;subst;exists b;auto.
    + intros [b' [H [R [P ->]]]]. injection H as H. subst b'. rewrite P.
      destruct (falls b),(sameTy (kind (returns h)) Nothing);try reflexivity;intuition congruence.
  - split;[discriminate|intros [? [H _]];discriminate].
Qed.
Definition procedureList n ds hs :=
  Forall2 (fun entry f => sourceProcedure n ds hs (snd entry) f : Prop)
    (A:= (string*headerInfo)%type).
Theorem procedures_exact n ds hs entries fs :
  functions n ds hs entries = Accepted fs <-> procedureList n ds hs entries fs.
Proof.
  unfold procedureList. split.
  - revert fs. induction entries as [|[x h] tail IH];intros fs H;cbn [functions] in H.
    + inversion H;constructor.
    + destruct (functionOf _ _ _ _) as [f|] eqn:F;[|discriminate].
      cbn [withinSite] in H. destruct (functions _ _ _ _) eqn:T;inversion H;subst.
      constructor;[apply procedure_exact,F|apply IH;reflexivity].
  - induction 1;[reflexivity|]. destruct x as [name h]. cbn [functions].
    apply procedure_exact in H. cbn [snd] in H. now rewrite H,IHForall2.
Qed.

Definition collectedProcedures n ts fs :=
  exists ds hs, declarationsAt n ts ds hs /\
    procedureList n ds hs hs fs /\
    (forall f, In f fs -> returnsFunded hs fs (code f)).
Theorem collected_exact n ts fs : resolve n ts = Some fs <-> collectedProcedures n ts fs.
Proof.
  unfold resolve,resolveDetailed,collectedProcedures. setoid_rewrite <- declarations_exact.
  destruct (Declarations.collect n ts) as [[ds hs]|] eqn:C.
  - cbn [demand]. split.
    + destruct (functions _ _ _ _) as [ps|] eqn:F;[|discriminate].
      destruct (contracts _ _) eqn:K;inversion 1;subst.
      exists ds,hs. split;[reflexivity|split;[apply procedures_exact,F|apply contracts_exact,K]].
    + intros [ds' [hs' [A [B D]]]]. inversion A;subst.
      apply procedures_exact in B. apply contracts_exact in D. now rewrite B,D.
  - split;[discriminate|intros [? [? [H _]]];discriminate].
Qed.
Definition sourceDerivation n s fs :=
  (exists ts, tokensOf s ts /\ grammarAt n ts /\ collectedProcedures n ts fs) /\
  validModule fs /\ ~entryDenial (map lower fs) /\ (forall f, In f fs -> funded (code f)).
Theorem source_derivation_exact n s fs :
  inspect n s = Accepted fs <-> sourceDerivation n s fs.
Proof.
  rewrite inspect_success. unfold resolvedAt,sourceDerivation.
  rewrite prefix_exact. setoid_rewrite funded_exact.
  setoid_rewrite recognize_exact. setoid_rewrite collected_exact.
  split;intros [[ts H] R];split;[exists ts;tauto|exact R|exists ts;tauto|exact R].
Qed.
Theorem derive_or_diagnose s :
  (exists! fs, sourceDerivation (inputBudget s) s fs) \/
  ((forall fs, ~sourceDerivation (inputBudget s) s fs) /\ exists! e, explain s = Some e).
Proof.
  destruct (checkFileDetailed s) as [fs|d] eqn:V;unfold checkFileDetailed in V.
  - left. exists fs. split;[apply source_derivation_exact,V|].
    intros p H. apply source_derivation_exact in H. congruence.
  - right. split.
    + intros p H. apply source_derivation_exact in H. congruence.
    + unfold explain,checkFileDetailed. rewrite V. exists d;cbn;split;congruence.
Qed.
Theorem derives_safe n s fs : sourceDerivation n s fs ->
  checkedProgram n s = Some (map lower fs) /\ safeExecution (map lower fs) /\ agreement n s.
Proof. now rewrite <- source_derivation_exact;apply success_certificate. Qed.

(* A failing function is preceded exclusively by successful ones. *)
Theorem first_function_failure n ds hs entries e :
  functions n ds hs entries = Rejected e <->
  exists prefix x h suffix earlier problem,
    entries = prefix ++ (x,h)::suffix /\ procedureList n ds hs prefix earlier /\
    functionOf n ds hs h = Rejected problem /\ e = pushSite (FunctionSite x) problem.
Proof.
  split.
  - induction entries as [|[x h] rest IH];cbn [functions];[discriminate|].
    destruct (functionOf _ _ _ _) as [f|err] eqn:F;cbn [withinSite].
    + destruct (functions _ _ _ _) eqn:T;[discriminate|].
      intros E. destruct (IH E) as [p [y [g [t [fs [d [R [L [A B]]]]]]]]].
      exists ((x,h)::p),y,g,t,(f::fs),d. split;[now rewrite R|].
      split;[constructor;[exact (proj1 (procedure_exact _ _ _ _ _) F)|exact L]|auto].
    + inversion 1;subst. exists [],x,h,rest,[],err. split;[reflexivity|split;[constructor|auto]].
  - intros [p [x [h [t [fs [d [-> [L [A ->]]]]]]]]].
    apply procedures_exact in L. revert fs L.
    induction p as [|[y g] p IH];intros fs L;cbn [List.app functions] in *.
    + now rewrite A.
    + destruct (functionOf n ds hs g) as [f|];[|discriminate]. cbn [withinSite] in *.
      destruct (functions n ds hs p) eqn:T;[now rewrite (IH _ eq_refl)|discriminate].
Qed.
