(* A decidable front end for a named, single-parameter scalar language.
   Identifiers are interned and declarations are registered before bodies.
   The erasure function is independent of inference. *)
From Coq Require Import List Bool Arith Lia ZArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Programs.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Inductive kind := Whole | Bit | Fraction | Real64 | StringK | CharK.
Definition kindEq (a b : kind) : {a=b}+{a<>b}. decide equality. Defined.
Definition availEq (a b : option kind) : {a=b}+{a<>b}.
Proof. decide equality. apply kindEq. Defined.
Definition meaning (k : kind) : sort :=
  match k with Whole => ints | Bit => bools | Fraction => ratios
  | Real64 => floats | StringK => strings | CharK => runes end.
Definition ctx (k : option kind) : scope :=
  match k with None => empty | Some a => parameter (meaning a) end.
Definition spend a (k : kind) := match a with Observe => Some k | Transfer => None end.
Definition immutable : mutability := fun _ => false.
Definition numeric (op : arith) (k : kind) :=
  match k,op with
  | Whole,_ => true
  | Fraction,Rem | Real64,Rem => false
  | Fraction,_ | Real64,_ => true | _,_ => false end.
Lemma arithmetic_checked op k : numeric op k = true ->
  signature2 (NumOp op) (meaning k) (meaning k) (meaning k).
Proof.
  destruct k; cbn; try discriminate; intros; [apply IntArith|apply RatArith|apply FloatArith];
  intro; subst; discriminate.
Qed.
Lemma comparison_checked op k :
  signature2 (Compare op) (meaning k) (meaning k) bools.
Proof. destruct k; cbn; constructor. Qed.

Inductive expr :=
| Number (z : Z) | Boolean (b : bool) | Decimal (f : spec_float)
| TextLit (xs : list nat) | Ref (name : nat)
| Arithmetic (op : arith) (x y : expr)
| Comparison (op : comparisonOp) (x y : expr)
| Rational (x : expr) | MatchText (r : Pattern.regex) (x : expr)
| CharacterAt (x i : expr)
| CallNamed (name : nat) (argument : expr)
| IfThen (guard yes no : expr)
| Lottery (values : list (Z * positive))
| Exact (t : Chance.tree).
Record declaration := Fn {
  identifier : nat ; binder : nat ; arg : kind ; res : kind ; body : expr
}.
Definition moduleDefs := list declaration.
Fixpoint resolve (ds : moduleDefs) id :=
  match ds with
  | [] => None
  | f::fs => if Nat.eqb id (identifier f) then Some 0 else option_map S (resolve fs id)
  end.
Lemma resolve_correct ds id i :
  resolve ds id = Some i ->
  exists f, nth_error ds i = Some f /\ identifier f = id.
Proof.
  revert i. induction ds as [|f ds IH]; intros i E; cbn in E; try discriminate.
  destruct (Nat.eqb _ _) eqn:N.
  - inversion E; subst. exists f. split; [reflexivity|symmetry; now apply Nat.eqb_eq].
  - destruct (resolve ds id) as [n|] eqn:H; inversion E; subst.
    apply IH. reflexivity.
Qed.
Definition defaultFn := Fn 0 0 Whole Whole (Number 0).
Definition lookup ds i := nth i ds defaultFn.
Definition types (ds : moduleDefs) : table :=
  fun i => Proto (meaning (arg (lookup ds i))) (meaning (res (lookup ds i))).
Definition scalarb n := (Z.of_nat n <=? 1114111)%Z &&
                      ((Z.of_nat n <? 55296)%Z || (57343 <? Z.of_nat n)%Z).
Lemma scalar_checked xs : forallb scalarb xs = true -> Forall scalar xs.
Proof.
  rewrite forallb_forall, Forall_forall. intros H x E. specialize (H x E).
  unfold scalarb in H. rewrite andb_true_iff, orb_true_iff, Z.leb_le, !Z.ltb_lt in H.
  exact H.
Qed.
Definition bag xs := tickets (map (fun x : Z * positive => (Int (fst x),snd x)) xs).
Lemma bag_checked xs : Forall ints (bag xs).
Proof.
  apply Forall_forall. intros v E. apply ticket_membership in E.
  destruct E as [w E]. apply in_map_iff in E. destruct E as [[z p] [H _]].
  inversion H. eexists; reflexivity.
Qed.

Fixpoint lower ds (e : expr) : term :=
  match e with
  | Number z => Leaf (Literal (Int z)) | Boolean b => Leaf (Literal (Truth b))
  | Decimal f => Leaf (Literal (Float f)) | TextLit s => Leaf (Literal (Str s))
  | Ref _ => Leaf (Local 0)
  | Arithmetic op x y => Both (NumOp op) (lower ds x) (lower ds y)
  | Comparison op x y => Both (Compare op) (lower ds x) (lower ds y)
  | Rational x => One (Op ToQ) (lower ds x)
  | MatchText r x => One (Op (Matches r)) (lower ds x)
  | CharacterAt x i => Both Index (lower ds x) (lower ds i)
  | CallNamed id x => One (Invoke (match resolve ds id with Some i => i | _ => 0 end)) (lower ds x)
  | IfThen g y n => Cond (lower ds g) (lower ds y) (lower ds n)
  | Lottery xs => Leaf (Draw (bag xs) free)
  | Exact t => Leaf (Odds t) end.

Definition checked := option (kind * option kind).
Fixpoint infer ds (name : option nat) (e : expr) (a : access) (k : option kind) : checked :=
  match e with
  | Number _ => Some (Whole,k) | Boolean _ => Some (Bit,k)
  | Decimal f => if valid_binary 53 1024 f then Some (Real64,k) else None
  | TextLit s => if forallb scalarb s then Some (StringK,k) else None
  | Ref x => match name,k with Some y,Some t =>
        if Nat.eqb x y then Some (t,spend a t) else None | _,_ => None end
  | Arithmetic op x y =>
      match infer ds name x Observe k with
      | Some (l,j) => match infer ds name y Observe j with
        | Some (r,h) => if kindEq l r then if numeric op l then Some (l,h) else None
                        else None
        | _ => None end | _ => None end
  | Comparison op x y =>
      match infer ds name x Observe k with
      | Some (l,j) => match infer ds name y Observe j with
        | Some (r,h) => if kindEq l r then Some (Bit,h) else None
        | _ => None end | _ => None end
  | Rational x => match infer ds name x Transfer k with
      | Some (Whole,j) => Some (Fraction,j) | _ => None end
  | MatchText _ x => match infer ds name x Observe k with
      | Some (StringK,j) => Some (Bit,j) | _ => None end
  | CharacterAt x i => match infer ds name x Observe k with
      | Some (StringK,j) => match infer ds name i Observe j with
        | Some (Whole,h) => Some (CharK,h) | _ => None end | _ => None end
  | CallNamed id x =>
      if match name with Some n => Nat.eqb n id | None => false end then None else
      match resolve ds id, infer ds name x Transfer k with
      | Some i,Some (t,j) => if kindEq t (arg (lookup ds i))
                             then Some (res (lookup ds i),j) else None
      | _,_ => None end
  | IfThen g y n => match infer ds name g Observe k with
      | Some (Bit,j) => match infer ds name y a j, infer ds name n a j with
        | Some (l,h), Some (r,w) =>
          if kindEq l r then if availEq h w then Some (l,h) else None else None
        | _,_ => None end | _ => None end
  | Lottery xs => match bag xs with [] => None | _ => Some (Whole,k) end
  | Exact t => match Chance.count t with None => None | _ => Some (Fraction,k) end
  end.

Lemma lookup_checked ds a t :
  typed immutable (types ds) a (ctx (Some t)) (Leaf (Local 0)) (meaning t)
        (ctx (spend a t)).
Proof.
  destruct a.
  - apply TLeaf. apply Lookup. reflexivity.
  - eapply TRestrict with (H:=forget (ctx (Some t)) 0).
    + apply TLeaf. apply Lookup. reflexivity.
    + intros; discriminate.
Qed.
Ltac checked_result := match goal with E : Some _ = Some _ |- _ => inversion E; subst; clear E end.
Theorem infer_sound ds name e :
  forall a k r h, infer ds name e a k = Some (r,h) ->
    typed immutable (types ds) a (ctx k) (lower ds e) (meaning r) (ctx h).
Proof.
  induction e; intros a k resultKind h E; cbn [infer] in E; cbn [lower].
  - checked_result. apply TLeaf, Constant. eexists; reflexivity.
  - checked_result. apply TLeaf, Constant. eexists; reflexivity.
  - destruct (valid_binary _ _ _) eqn:V; try discriminate. checked_result.
    apply TLeaf, Constant. eexists; split; [reflexivity|exact V].
  - destruct (forallb _ _) eqn:F; try discriminate. checked_result.
    apply TLeaf, Constant. exists xs. split; auto using scalar_checked.
  - destruct name,k; try discriminate. destruct (Nat.eqb _ _); try discriminate.
    checked_result. apply lookup_checked.
  - destruct (infer _ _ e1 _ _) as [[l j]|] eqn:L; try discriminate.
    destruct (infer _ _ e2 _ _) as [[r w]|] eqn:R; try discriminate.
    destruct kindEq as [B|]; try discriminate. subst r.
    destruct (numeric op l) eqn:N; try discriminate. checked_result.
    eapply TBoth; [apply IHe1; exact L|apply IHe2; exact R|apply arithmetic_checked; assumption].
  - destruct (infer _ _ e1 _ _) as [[l j]|] eqn:L; try discriminate.
    destruct (infer _ _ e2 _ _) as [[r w]|] eqn:R; try discriminate.
    destruct kindEq as [B|]; try discriminate. subst r. checked_result.
    eapply TBoth; [apply IHe1; exact L|apply IHe2; exact R|apply comparison_checked].
  - destruct (infer _ _ e _ _) as [[[] j]|] eqn:L; try discriminate.
    checked_result. eapply TOp; [apply IHe; exact L|apply Primitive, AsRatio].
  - destruct (infer _ _ e _ _) as [[[] j]|] eqn:L; try discriminate.
    checked_result. eapply TOp; [apply IHe; exact L|apply Primitive, MatchString].
  - destruct (infer _ _ e1 _ _) as [[[] j]|] eqn:L; try discriminate.
    destruct (infer _ _ e2 _ _) as [[[] w]|] eqn:R; try discriminate.
    checked_result. eapply TBoth; [apply IHe1; exact L|apply IHe2; exact R|apply ReadRune].
  - match type of E with context [if ?b then _ else _] => destruct b end; try discriminate.
    destruct (resolve _ _) as [i|] eqn:F; try discriminate.
    destruct (infer _ _ e _ _) as [[t j]|] eqn:L; try discriminate.
    destruct kindEq; try discriminate. subst t. checked_result.
    eapply TOp; [apply IHe; exact L|exact (Invocation immutable (types ds) (ctx h) i)].
  - destruct (infer _ _ e1 _ _) as [[[] j]|] eqn:G; try discriminate.
    destruct (infer _ _ e2 _ _) as [[l w]|] eqn:L; try discriminate.
    destruct (infer _ _ e3 _ _) as [[r u]|] eqn:R; try discriminate.
    destruct kindEq; try discriminate. destruct availEq; try discriminate.
    subst r u. checked_result.
    eapply TCond; [exact (IHe1 _ _ _ _ G)|apply IHe2; exact L|apply IHe3; exact R].
  - destruct (bag values) eqn:B; try discriminate. checked_result.
    apply TLeaf, Random; [discriminate|rewrite <- B; apply bag_checked].
  - destruct (Chance.count _) eqn:N; try discriminate. checked_result.
    apply TLeaf, Probability. apply Chance.exact_paths. eauto.
Qed.

Definition checkFn ds f :=
  match infer ds (Some (binder f)) (body f) Transfer (Some (arg f)) with
  | None => false | Some (k,_) => if kindEq k (res f) then true else false end.
Fixpoint distinct (xs : list nat) :=
  match xs with [] => true
  | x::rest => negb (existsb (Nat.eqb x) rest) && distinct rest end.
Lemma distinct_valid xs : distinct xs = true -> NoDup xs.
Proof.
  induction xs; [constructor|]. cbn. rewrite andb_true_iff, negb_true_iff.
  intros [N D]. constructor; [|auto]. intro M.
  assert (existsb (Nat.eqb a) xs = true) by
    (apply existsb_exists; exists a; split; auto using Nat.eqb_refl).
  congruence.
Qed.
Definition checkModule ds :=
  distinct (map identifier ds) && forallb (checkFn ds) ds.
Definition bodiesOf ds : bodies := fun i => lower ds (body (lookup ds i)).
Theorem link_checked ds : checkModule ds = true ->
  wellLinked immutable (types ds) (bodiesOf ds).
Proof.
  unfold checkModule. rewrite andb_true_iff, forallb_forall. intros [_ H] i.
  assert (C : checkFn ds (lookup ds i) = true).
  { unfold lookup. destruct (lt_dec i (length ds)).
    - apply H. apply nth_In; auto.
    - rewrite nth_overflow; [reflexivity|lia]. }
  unfold checkFn in C. destruct (infer _ _ _ _ _) as [[k j]|] eqn:E; try discriminate.
  destruct kindEq as [A|]; try discriminate. subst k.
  exists (ctx j). exact (infer_sound ds _ _ _ _ E).
Qed.

(* Reject failed deterministic closed subexpressions even inside a branch
   that the parent will skip. Calls and draws are checked structurally. *)
Fixpoint constant (e : expr) :=
  match e with
  | Ref _ | CallNamed _ _ | Lottery _ => false
  | Arithmetic _ x y | Comparison _ x y | CharacterAt x y => constant x && constant y
  | MatchText _ x | Rational x => constant x
  | IfThen g x y => constant g && constant x && constant y
  | _ => true end.
Definition foldConstant e :=
  evalTerm (sourceCalls (bodiesOf []) 0) Transfer (lower [] e)
           (State (fun _ => None) (fun _ => 0) 0 (fun _ => 0)).
Definition constantOK e :=
  if constant e then match foldConstant e with Some (ok _) => true | _ => false end
  else true.
Fixpoint diagnostics (e : expr) :=
  constantOK e &&
  match e with
  | Decimal f => match f with S754_infinity _ | S754_nan => false
                            | _ => valid_binary 53 1024 f end
  | Arithmetic _ x y | Comparison _ x y | CharacterAt x y => diagnostics x && diagnostics y
  | MatchText _ x | Rational x | CallNamed _ x => diagnostics x
  | IfThen g x y => diagnostics g && diagnostics x && diagnostics y
  | _ => true end.
Theorem constant_success e : diagnostics e = true -> constant e = true ->
  exists v s, foldConstant e = Some (ok (v,s)).
Proof.
  assert (H : diagnostics e = true -> constantOK e = true).
  { destruct e; cbn [diagnostics]; rewrite andb_true_iff; tauto. }
  intros D C. specialize (H D). unfold constantOK in H. rewrite C in H.
  destruct (foldConstant e) as [[[v s]| |]|]; try discriminate; eauto.
Qed.
Definition accept ds e :=
  if checkModule ds then
    if diagnostics e && forallb (fun f => diagnostics (body f)) ds
    then option_map fst (infer ds None e Transfer None) else None
  else None.
Definition start b clock entropy := State (fun _ => None) b clock entropy.
Definition runChecked ds e depth b clock entropy :=
  target (bodiesOf ds) depth (lower ds e) (start b clock entropy).
Theorem checked_execution ds e k b clock entropy :
  accept ds e = Some k ->
  forall depth,
    let result := runChecked ds e depth b clock entropy in
    result = evalTerm (sourceCalls (bodiesOf ds) depth) Transfer (lower ds e)
                      (start b clock entropy) /\
    result <> Some stuck /\
    forall v s, result = Some (ok (v,s)) ->
      meaning k (raw v) /\ clock <= now s /\ (forall i, budget s i <= b i).
Proof.
  unfold accept. destruct (checkModule ds) eqn:C; [|discriminate].
  destruct (_ && _) eqn:Diag; [|discriminate].
  destruct (infer _ _ _ _ _) as [[a j]|] eqn:E; [|discriminate].
  intro H. inversion H; subst. intro depth. cbv zeta. unfold runChecked.
  pose proof (link_checked ds C) as L.
  pose proof (infer_sound ds _ _ _ _ E) as T.
  assert (W : holds (ctx None) (start b clock entropy)) by (intros ? ? F; discriminate).
  split; [apply compiler_correct|]. split; [apply (compiled_safety L T W depth)|].
  intros v t R. split; [apply (successful_result depth L T W R)|].
  apply (@compiled_effects (bodiesOf ds) (lower ds e) (start b clock entropy) v t).
  exists depth. exact R.
Qed.
