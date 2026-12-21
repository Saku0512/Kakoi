(* A finite probability tree. A parent path has one child distribution.
   Bind keeps the parent's environment, threads that path's remaining
   credits, and multiplies masses. Absence of any required subtree
   prevents a derivation, even when other branches are successful. *)
From Coq Require Import List Bool ZArith QArith.QArith QArith.Qcanon.
Require Import Kakoi Domains Rules Spans ModuleCheck Schema Values Models.
Import ListNotations.
Open Scope list_scope.
Set Implicit Arguments.
Definition paths := list (datum*budgets*Qc).
Definition branch := datum -> budgets -> paths -> Prop.
Definition gives (v:option datum) (b:budgets) (xs:paths) :=
  exists x, v = Some x /\ xs = [(x,b,1%Qc)].
Definition scaled (p:Qc) (xs:paths) :=
  map (fun y => (fst y,Qcmult p (snd y))) xs.
Inductive expandPaths (f:branch) : paths -> paths -> Prop :=
| NoPaths : expandPaths f [] []
| WithPaths x b p more children tail :
    f x b children -> expandPaths f more tail ->
    expandPaths f ((x,b,p)::more) (scaled p children ++ tail).
Definition bindPaths (P:paths -> Prop) (f:branch) (ys:paths) :=
  exists xs, P xs /\ expandPaths f xs ys.
Definition defines (v:dist datum) (P:paths -> Prop) := forall xs, v = Some xs <-> P xs.
Lemma gives_exact v s : defines (lift v s) (gives v s).
Proof.
  intros xs. unfold gives,lift,single. destruct v;split;try discriminate;
    [intros H;inversion H;eauto| | ];intros [x [H E]];congruence.
Qed.
Lemma show_exists (xs:paths) (P:paths -> Prop) : (exists zs, Some xs = Some zs /\ P zs) <-> P xs.
Proof. split;[intros [zs [H G]];congruence|eauto]. Qed.
Lemma bind_exact m P (f:datum -> budgets -> dist datum) F :
  defines m P -> (forall v b, defines (f v b) (F v b)) ->
  defines (chain m f) (bindPaths P F).
Proof.
  intros A B ys. unfold bindPaths. unfold defines in *. setoid_rewrite <- A. unfold chain.
  destruct m as [xs|];[|split;[discriminate|intros [? [H _]];discriminate]].
  rewrite (show_exists xs (fun zs => expandPaths F zs ys)).
  clear A. revert ys. induction xs as [|[[x b] p] more IH];intros ys;cbn [traverse fst snd].
  - split;inversion 1;constructor.
  - split.
    + destruct (f x b) as [children|] eqn:C;[|discriminate].
      destruct (traverse _ more) as [tail|] eqn:T;[|discriminate].
      inversion 1;subst. constructor;[apply B;exact C|apply IH;reflexivity].
    + inversion 1;subst. match goal with
      | H : F x b ?children, J : expandPaths F more ?tail |- _ =>
        apply B in H;apply IH in J;rewrite H;
        destruct (traverse _ more);inversion J;subst;reflexivity end.
Qed.

Inductive consumes (i:nat) : budgets -> budgets -> Prop :=
| Free : consumes i [] []
| Debit n s : consumes i ((i,S n)::s) ((i,n)::s)
| Keep j n s t : i <> j -> consumes i s t -> consumes i ((j,n)::s) ((j,n)::t).
Theorem consumes_exact i s t : spend i s = Some t <-> consumes i s t.
Proof.
  split.
  - revert t. induction s as [|[j n] s IH];intros t H;cbn [spend] in H.
    + inversion H;constructor.
    + destruct (Nat.eqb i j) eqn:E.
      * apply Nat.eqb_eq in E;subst. destruct n;inversion H;constructor.
      * destruct (spend i s);inversion H;subst. constructor;[now apply Nat.eqb_neq|apply IH;auto].
  - induction 1;cbn [spend];try reflexivity.
    + now rewrite Nat.eqb_refl.
    + now rewrite (proj2 (Nat.eqb_neq _ _) H),IHconsumes.
Qed.
Definition readPaths env i s xs := exists b, consumes i s b /\ gives (env i) b xs.
Lemma reads_exact env i s :
  defines (let? b := spend i s in lift (env i) b) (readPaths env i s).
Proof.
  intros xs. unfold readPaths. setoid_rewrite <- consumes_exact.
  destruct (spend i s) as [b|];[|split;[discriminate|intros [? [E _]];discriminate]].
  rewrite (gives_exact (env i) b xs). split;[eauto|intros [? [E G]];congruence].
Qed.
Definition uniformPaths (vs:list datum) s (xs:paths) :=
  vs <> [] /\ Forall2 (fun v x => x = (v,s,Q2Qc (1 # Pos.of_nat (length vs)))) vs xs.
Lemma uniform_exact vs s : defines (chances vs s) (uniformPaths vs s).
Proof.
  intros xs. unfold uniformPaths. destruct vs as [|v vs];[cbn;intuition congruence|].
  cbn [chances]. remember (Q2Qc _) as p. clear Heqp.
  assert (A:forall ws ys, map (fun w:datum => (w,s,p)) ws = ys <->
    Forall2 (fun w y => y = (w,s,p)) ws ys).
  { split.
    - intros <-. induction ws;constructor;auto.
    - induction 1;cbn;congruence. }
  rewrite <- A. intuition congruence.
Qed.
Definition short op x := match op,x with Both,Truth false | Either,Truth true => true | _,_ => false end.
Fixpoint eventPaths env e b : paths -> Prop :=
  match e with
  | Lit _ v | @Witness _ v _ => gives (Some v) b
  | Get i | GetView i => readPaths env i b
  | Forget a => eventPaths env a b
  | Negate a => bindPaths (eventPaths env a b) (fun x => gives (resultValue (unaryEval Minus x)))
  | Invert a => bindPaths (eventPaths env a b) (fun x => gives (resultValue (unaryEval Not x)))
  | Bin op a c => bindPaths (eventPaths env a b) (fun x h =>
      if short op x then gives (Some x) h
      else bindPaths (eventPaths env c h) (fun y => gives (applyBin op x y)))
  | MapOne u a => bindPaths (eventPaths env a b) (fun x => gives (reduce1 u x))
  | MapTwo op a c => bindPaths (eventPaths env a b) (fun x h =>
      bindPaths (eventPaths env c h) (fun y => gives (reduce2 op x y)))
  | Pick zs => uniformPaths (map Int (expandZ zs)) b
  | @Lottery xs _ _ _ => uniformPaths xs b
  | _ => fun _ => False end.
Theorem event_exact env e : forall s, defines (model env e s) (eventPaths env e s).
Proof.
  induction e;intro s;cbn [model eventPaths];try apply reads_exact;try apply IHe;
    try apply uniform_exact;try solve [intros xs;split;[discriminate|contradiction]];
    try solve [apply (gives_exact (Some _) _)|apply bind_exact;[apply IHe|intros;apply gives_exact]].
  - apply bind_exact;[apply IHe1|]. intros x h.
    destruct op,x;try destruct b;cbn [short];try apply (gives_exact (Some _) _).
    all: apply bind_exact;[apply IHe2|intros;apply gives_exact].
  - apply bind_exact;[apply IHe1|]. intros x h. apply bind_exact;[apply IHe2|intros;apply gives_exact].
Qed.
Fixpoint boundPaths env (bs:list (nat*expr)) e b : paths -> Prop :=
  match bs with
  | [] => eventPaths env e b
  | (i,a)::rest => bindPaths (eventPaths env (tree a) b) (fun v h =>
      boundPaths (fun j => if Nat.eqb i j then Some v else env j) rest e
        (readCount i (limits (info (label a))) ++ h)) end.
Theorem bindings_exact env bs e s :
  defines (letPaths env bs e s) (boundPaths env bs e s).
Proof.
  revert env s. induction bs as [|[i a] tail IH];intros env s;cbn [letPaths boundPaths].
  - apply event_exact.
  - apply bind_exact;[apply event_exact|intros;apply IH].
Qed.
Inductive trueMass : paths -> Qc -> Prop :=
| EndEvent : trueMass [] 0%Qc
| Hit b p xs q : trueMass xs q -> trueMass ((Truth true,b,p)::xs) (p+q)%Qc
| Miss b p xs q : trueMass xs q -> trueMass ((Truth false,b,p)::xs) q.
Theorem mass_exact xs q :
  (exists ms, traverse eventMass xs = Some ms /\ fold_right Qcplus 0%Qc ms = q) <-> trueMass xs q.
Proof.
  split.
  - revert q. induction xs as [|[[v b] p] xs IH];intros q [ms [H <-]];cbn [traverse] in H.
    + inversion H;constructor.
    + unfold eventMass in H. cbn [fst snd] in H. destruct v;try discriminate.
      destruct (traverse _ xs) as [tail|] eqn:T;destruct b0;inversion H;subst;cbn [fold_right].
      * constructor;apply IH;eauto.
      * rewrite Qcplus_0_l. constructor;apply IH;eauto.
  - induction 1.
    + exists [];auto.
    + destruct IHtrueMass as [ms [T E]]. exists (p::ms). cbn [traverse eventMass fst snd fold_right].
      now rewrite T,E.
    + destruct IHtrueMass as [ms [T E]]. exists (0%Qc::ms). cbn [traverse eventMass fst snd fold_right].
      now rewrite T,E,Qcplus_0_l.
Qed.
Definition probability env bs e p :=
  exists xs, boundPaths (captured env) bs e [] xs /\
    (fold_right Qcplus 0%Qc (map snd xs) == 1)%Q /\ trueMass xs p.
Theorem odds_exact env bs e p : exactOdds env bs e = Some p <-> probability env bs e p.
Proof.
  split.
  - intros H. destruct (certified_mass env bs e H) as [xs [ms [A [B [C D]]]]].
    exists xs. split;[apply bindings_exact,A|split;[exact C|apply mass_exact;exists ms;auto]].
  - intros [xs [A [B C]]]. apply bindings_exact in A. apply mass_exact in C as [ms [H <-]].
    unfold exactOdds. rewrite A,H. apply Qeq_eq_bool in B. now rewrite B.
Qed.
