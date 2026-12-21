(* Resolution rounds. The specification below has no fuel. A completed
   derivation ends when all definitions have entries. An unsuccessful
   round with no additions cannot be repeated to obtain a success. *)
From Coq Require Import List String Bool Arith Lia.
Require Import Kakoi Domains Scanning ModuleCheck Schema SourceTypes Declarations.
Import ListNotations.
Open Scope list_scope.
Open Scope nat_scope.

Lemma absent_exact {A} (ds:list (string*A)) x :
  absent ds x = true <-> ~In x (map fst ds).
Proof.
  induction ds as [|[y d] ds IH];[cbn;tauto|].
  unfold absent,lookup in *. cbn [find map In fst].
  destruct (String.eqb x y) eqn:E.
  - apply String.eqb_eq in E. cbn. intuition congruence.
  - apply String.eqb_neq in E. intuition congruence.
Qed.
Definition installType hs (ds:types) a :=
  if absent ds (spelling a) then
    match declaration ds hs a with Some d => (spelling a,d)::ds | None => ds end
  else ds.
Lemma round_invariant hs defs ds :
  NoDup (map fst ds) ->
  NoDup (map fst (fold_left (installType hs) defs ds)) /\
  exists prefix, fold_left (installType hs) defs ds = prefix ++ ds.
Proof.
  revert ds. induction defs as [|a rest IH];intros ds N;cbn [fold_left].
  - split;[exact N|exists [];auto].
  - unfold installType at 2 4. destruct (absent ds (spelling a)) eqn:A;[|apply IH,N].
    destruct (declaration ds hs a) as [d|] eqn:D;[|apply IH,N].
    assert (G:NoDup (map fst ((spelling a,d)::ds))).
    { constructor;[apply absent_exact,A|exact N]. }
    destruct (IH _ G) as [H [xs E]]. split;[exact H|].
    exists (xs ++ [(spelling a,d)]). rewrite <- app_assoc. exact E.
Qed.
Inductive completeTypes fns defs : types -> types -> Prop :=
| AllTypes ds : List.length ds = List.length defs -> completeTypes fns defs ds ds
| AddTypes ds more final :
    List.length ds <> List.length defs ->
    pass ds defs fns = more -> List.length ds < List.length more ->
    completeTypes fns defs more final -> completeTypes fns defs ds final.
Lemma complete_grows fns defs ds final : completeTypes fns defs ds final ->
  List.length ds <= List.length defs.
Proof. induction 1;lia. Qed.
Lemma resolve_sound fns defs n ds final :
  NoDup (map fst ds) -> resolveTypes fns n ds defs = Some final ->
  completeTypes fns defs ds final /\ NoDup (map fst final).
Proof.
  revert ds. induction n as [|n IH];intros ds H;
    cbn [resolveTypes];destruct (Nat.eqb _ _) eqn:L.
  all: try solve [inversion 1;subst;split;[constructor;apply Nat.eqb_eq,L|assumption]].
  - discriminate.
  - destruct (Nat.eqb (List.length ds) (List.length (pass ds defs fns))) eqn:P;[discriminate|].
    destruct (round_invariant (available ds fns) defs ds H) as [N [prefix E]].
    intro R. destruct (IH _ N R) as [T U]. split;[|exact U].
    eapply AddTypes;[apply Nat.eqb_neq,L|reflexivity| |exact T].
    apply Nat.eqb_neq in P. change (pass ds defs fns = prefix ++ ds) in E.
    rewrite E,length_app in P |- *. lia.
Qed.
Theorem resolve_complete fns defs ds final :
  completeTypes fns defs ds final -> forall n, List.length defs <= n + List.length ds ->
  resolveTypes fns n ds defs = Some final.
Proof.
  induction 1;intros n B.
  - destruct n;cbn [resolveTypes];now rewrite (proj2 (Nat.eqb_eq _ _) H).
  - pose proof (complete_grows _ _ _ _ H2). destruct n;[lia|].
    cbn [resolveTypes]. rewrite (proj2 (Nat.eqb_neq _ _) H),H0,
      (proj2 (Nat.eqb_neq (List.length ds) (List.length more)) ltac:(lia)). apply IHcompleteTypes;lia.
Qed.
Theorem type_rounds_exact fns defs ds :
  resolveTypes fns (List.length defs) [] defs = Some ds <-> completeTypes fns defs [] ds.
Proof.
  split;[intro R;exact (proj1 (resolve_sound _ _ _ [] _ (NoDup_nil _) R))|].
  intro H. apply resolve_complete;[exact H|cbn;lia].
Qed.

Definition headerOf n ds a h := exists f,
  readFunction n ds (idOf a) (rhs a) = Some (f,[]) /\ h = (spelling a,f).
Lemma header_list n ds fns hs :
  traverse (fun a =>
    let? (f,r) := readFunction n ds (idOf a) (rhs a) in
    match r with [] => Some (spelling a,f) | _ => None end) fns = Some hs <->
  Forall2 (headerOf n ds) fns hs.
Proof.
  split.
  - revert hs. induction fns as [|a fns IH];intros hs H;cbn [traverse] in H.
    + inversion H;constructor.
    + destruct (readFunction _ _ _ _) as [[f [|t r]]|] eqn:R;try discriminate.
      destruct (traverse _ fns);inversion H;subst.
      constructor;[unfold headerOf;eauto|apply IH;auto].
  - induction 1;[reflexivity|]. destruct H as [f [R ->]].
    cbn [traverse]. now rewrite R,IHForall2.
Qed.
Definition memberLinked ds (p:string*desc) :=
  needsFamily (snd p) = true -> hasFamily ds (fst p) = true.
Lemma linked_exact ds :
  forallb (fun p => negb (needsFamily (snd p)) || hasFamily ds (fst p)) ds = true <->
  Forall (memberLinked ds) ds.
Proof.
  rewrite forallb_forall,Forall_forall. unfold memberLinked.
  split;intros H p I;specialize (H p I);
    destruct (needsFamily _),(hasFamily _ _);cbn in *;intuition congruence.
Qed.
Definition declarationsAt n ts ds hs :=
  exists raw fns defs,
    separate (S (List.length ts)) [] ts = Some raw /\
    partition (fun d => String.eqb (tag d) "fn") (map snd raw) = (fns,defs) /\
    completeTypes fns defs [] ds /\ Forall (memberLinked ds) ds /\
    Forall2 (headerOf n ds) fns hs.
Theorem declarations_exact n ts ds hs :
  Declarations.collect n ts = Some (ds,hs) <-> declarationsAt n ts ds hs.
Proof.
  unfold Declarations.collect,declarationsAt. split.
  - destruct (separate _ _ _) as [raw|] eqn:S;[|discriminate].
    destruct (partition _ _) as [fns defs] eqn:P.
    destruct (resolveTypes _ _ _ _) as [m|] eqn:T;[|discriminate].
    destruct (forallb _ _) eqn:L;[|discriminate].
    destruct (traverse _ _) as [h|] eqn:H;inversion 1;subst.
    exists raw,fns,defs. split;[reflexivity|split;[exact P|]].
    split;[apply type_rounds_exact,T|split;[apply linked_exact,L|apply header_list,H]].
  - intros [raw [fns [defs [S [P [T [L H]]]]]]].
    apply type_rounds_exact in T. apply linked_exact in L. apply header_list in H.
    now rewrite S,P,T,L,H.
Qed.
Theorem unique_types n ts ds hs : declarationsAt n ts ds hs -> NoDup (map fst ds).
Proof.
  intros [raw [fns [defs [_ [_ [T _]]]]]].
  apply type_rounds_exact in T. exact (proj2 (resolve_sound _ _ _ [] _ (NoDup_nil _) T)).
Qed.
