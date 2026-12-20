(* Dynamic selections on an annotated receiver. A path expression evaluates
   each index on the current machine state. No intermediate component read. *)
From Coq Require Import List Arith Bool ZArith.
Require Import Kakoi Domains Effects Paths Programs Statements.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Inductive selector := Label (id : nat) | Position (index : term).
Definition observeEnd s v m p d := observePath s p m v d.
Fixpoint walk F m (steps : list selector) s v p d : output :=
  let endTime := earliest (deadline m) d in
  if before (now s) endTime then
    match steps with
    | [] => Some (observeEnd s v m p d)
    | Label k::rest =>
        nextR (Some (unaryEval (Field k) v))
          (fun w => walk F m rest s w (p++[k]) d)
    | Position e::rest =>
        nextR (evalCode F Observe e s) (fun z =>
          let d' := earliest d (expiry (rights (fst z))) in
          let t := snd z in
          if before (now t) (earliest (deadline m) d') then
            match raw (fst z) with
            | Int i => nextR (Some (pairEval Index v (Int i)))
                (fun w => walk F m rest t w (p++[Z.to_nat i]) d')
            | _ => Some stuck end
          else Some (fail DeadlineReached))
    end
  else Some (fail DeadlineReached).
Inductive chainType (M : mutability) (D : table) :
    scope -> sort -> list selector -> scope -> sort -> Prop :=
| Stop K A : chainType M D K A [] K A
| KeyStep K A k rest J B :
    chainType M D K A rest J B ->
    chainType M D K (hasField k A) (Label k::rest) J B
| IndexStep K A e H T rest J B :
    typed M D Observe K e ints H ->
    signature2 Index A ints T ->
    chainType M D H T rest J B ->
    chainType M D K A (Position e::rest) J B.

Theorem walk_safe M D K A steps J B F m :
  chainType M D K A steps J B -> obeys F D ->
  forall s v p d, holds K s -> A v ->
    supports (post J B) (walk F m steps s v p d).
Proof.
  intros T O. induction T; intros s v p d W V; cbn [walk];
    destruct (before _ _) eqn:L; [|exact Logic.I| |exact Logic.I| |exact Logic.I].
  - unfold observeEnd, observePath. apply deliver_safe. split; assumption.
  - eapply sequence_safe with (P:=A).
    + exact (unary_safe v (SelectField k A) V).
    + intros w U. apply IHT; auto.
  - unfold evalCode. rewrite closed_code. eapply sequence_safe.
    + exact (term_safety H0 O W).
    + intros [q t] [[i E] U]. cbn [fst snd] in E,U |- *. rewrite E.
      destruct (before (now t) _); [|exact Logic.I].
      eapply sequence_safe with (P:=T).
      * eapply pair_safe; [exact H1|exact V|eexists; reflexivity].
      * intros w Y. apply IHT; auto.
Qed.

(* A successful walk factors into a trace of index evaluations and
   exactly one final observation. This specifies the intermediate bank
   just before the path is charged. *)
Inductive traversed (F : functions) (m : layout) :
  list selector -> state -> datum -> path -> option nat ->
  state -> datum -> path -> option nat -> Prop :=
| Finish s v p d :
    before (now s) (earliest (deadline m) d) = true ->
    traversed F m [] s v p d s v p d
| FieldDone k rest s v p d w t u q h :
    before (now s) (earliest (deadline m) d) = true ->
    unaryEval (Field k) v = ok w ->
    traversed F m rest s w (p++[k]) d t u q h ->
    traversed F m (Label k::rest) s v p d t u q h
| IndexDone e rest s v p d a x i w t u q h :
    before (now s) (earliest (deadline m) d) = true ->
    evalCode F Observe e s = Some (ok (a,x)) ->
    raw a = Int i ->
    before (now x) (earliest (deadline m) (earliest d (expiry (rights a)))) = true ->
    pairEval Index v (Int i) = ok w ->
    traversed F m rest x w (p++[Z.to_nat i]) (earliest d (expiry (rights a))) t u q h ->
    traversed F m (Position e::rest) s v p d t u q h.
Theorem factor_walk F m steps s v p d y z :
  walk F m steps s v p d = Some (ok (y,z)) ->
  exists t u q h, traversed F m steps s v p d t u q h /\
                  observePath t q m u h = ok (y,z).
Proof.
  revert s v p d. induction steps as [|[k|e] rest IH]; intros s v p d E;
    cbn [walk] in E; destruct (before _ _) eqn:L; try discriminate.
  - exists s,v,p,d. split; [constructor; exact L|inversion E; reflexivity].
  - destruct (unaryEval _ _) as [w| |] eqn:U; try discriminate.
    destruct (IH _ _ _ _ E) as [t [u [q [h [T O]]]]].
    exists t,u,q,h. split; [eapply FieldDone; eauto|exact O].
  - destruct (evalCode _ _ _ _) as [[[a x]| |]|] eqn:A; try discriminate.
    cbn [nextR fst snd] in E. destruct (before (now x) _) eqn:B; try discriminate.
    destruct (raw a) eqn:R; try discriminate.
    destruct (pairEval _ _ _) as [w| |] eqn:V; try discriminate.
    destruct (IH _ _ _ _ E) as [t [u [q [h [T O]]]]].
    exists t,u,q,h. split; [eapply IndexDone; eauto|exact O].
Qed.
Theorem dynamic_charge F m steps s v y z :
  walk F m steps s v [] None = Some (ok (y,z)) ->
  exists t u q h, traversed F m steps s v [] None t u q h /\
    raw y = u /\ owed y = [] /\ before (now t) h = true /\
    (forall row, In row m -> before (now t) (expiry (own row)) = true) /\
    forall i, let request := exists row, In row m /\ affected q row /\ In i (due row) in
      (request -> budget t i = S (budget z i)) /\
      (~ request -> budget t i = budget z i).
Proof.
  intro R. destruct (factor_walk F m steps s v [] None R) as [t [u [q [h [T O]]]]].
  exists t,u,q,h. split; [exact T|]. eapply observation_exact; exact O.
Qed.
Theorem compiled_selection M D P K A steps J B s v m depth :
  wellLinked M D P -> chainType M D K A steps J B -> holds K s -> A v ->
  let r := walk (compiledCalls (compileBodies P) depth) m steps s v [] None in
  r <> Some stuck /\ forall w t, r = Some (ok (w,t)) -> B (raw w) /\ holds J t.
Proof.
  intros L T W V r.
  assert (O : obeys (compiledCalls (compileBodies P) depth) D).
  { intros f p u H X Y. rewrite calls_agree. apply (recursion_safe L depth); auto. }
  assert (R : supports (post J B) r) by exact (walk_safe m T O v [] None W V).
  split; [intro E; rewrite E in R; exact R|].
  intros w t E. rewrite E in R. exact R.
Qed.
