(* Decoded data domains for Draft 0.2. No primitive floating-point axioms. *)
From Coq Require Import List Bool ZArith Lia QArith.QArith QArith.Qcanon
  Floats.SpecFloat.
Require Import Kakoi Binary64.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Module Pattern.
(* Parsed regexps. Ranges and complemented classes are predicates on scalars.
   Anchors at the outside of a full match have no observable effect. *)
Inductive regex :=
| Zero | Eps | Class (p : nat -> bool)
| Alt (a b : regex) | Cat (a b : regex) | Star (r : regex).
Fixpoint times n r := match n with 0 => Eps | S k => Cat r (times k r) end.
Fixpoint upto n r :=
  match n with 0 => Eps | S k => Alt Eps (Cat r (upto k r)) end.
Definition bounded lo hi r := Cat (times lo r) (upto (hi-lo) r).
Definition atLeast lo r := Cat (times lo r) (Star r).
Fixpoint nullable r :=
  match r with
  | Eps | Star _ => true
  | Zero | Class _ => false
  | Alt a b => nullable a || nullable b
  | Cat a b => nullable a && nullable b
  end.
Fixpoint deriv c r :=
  match r with
  | Zero | Eps => Zero
  | Class p => if p c then Eps else Zero
  | Alt a b => Alt (deriv c a) (deriv c b)
  | Cat a b => Alt (Cat (deriv c a) b) (if nullable a then deriv c b else Zero)
  | Star a => Cat (deriv c a) (Star a)
  end.
Fixpoint matches r s :=
  match s with [] => nullable r | c::cs => matches (deriv c r) cs end.

Definition concat (P Q : list nat -> Prop) s :=
  exists l r, s = l ++ r /\ P l /\ Q r.
Inductive closure (P : list nat -> Prop) : list nat -> Prop :=
| EmptyWord : closure P []
| RepeatWord c cs rest :
    P (c::cs) -> closure P rest -> closure P ((c::cs) ++ rest).
Fixpoint lang r (s : list nat) : Prop :=
  match r with
  | Zero => False | Eps => s = []
  | Class p => exists c, s = [c] /\ p c = true
  | Alt a b => lang a s \/ lang b s
  | Cat a b => concat (lang a) (lang b) s
  | Star a => closure (lang a) s
  end.
Lemma empty_correct r : nullable r = true <-> lang r [].
Proof.
  induction r; cbn.
  - split; [discriminate|tauto].
  - tauto.
  - split; [discriminate|intros [? [E _]]; discriminate].
  - rewrite orb_true_iff, IHr1, IHr2. tauto.
  - rewrite andb_true_iff, IHr1, IHr2. split.
    + intros [A B]. exists [],[]. auto.
    + intros [[|c s] [t [E [A B]]]]; [cbn in E; subst; auto|discriminate].
  - split; [intro; constructor|auto].
Qed.
Lemma derivative r c s : lang (deriv c r) s <-> lang r (c::s).
Proof.
  revert s. induction r; intros s; cbn.
  - tauto.
  - split; [tauto|discriminate].
  - destruct (p c) eqn:P; cbn; split.
    + intros ->. exists c. auto.
    + intros [x [E _]]. inversion E. reflexivity.
    + tauto.
    + intros [x [E H]]. inversion E; subst. congruence.
  - rewrite IHr1, IHr2. tauto.
  - split.
    + intros [[l [t [-> [L R]]]]|H].
      * exists (c::l),t. cbn. rewrite IHr1 in L. auto.
      * destruct (nullable r1) eqn:N; [|contradiction].
        exists [],(c::s). cbn. rewrite IHr2 in H. apply empty_correct in N. auto.
    + intros [[|x l] [t [E [L R]]]].
      * cbn in E. subst. right. apply empty_correct in L. rewrite L, IHr2. auto.
      * inversion E; subst. left. exists l,t. rewrite IHr1. auto.
  - split.
    + intros [l [t [-> [L R]]]]. apply IHr in L. exact (@RepeatWord (lang r) c l t L R).
    + intro H. inversion H; subst. unfold concat. eexists _,_. split; [reflexivity|].
      rewrite IHr. auto.
Qed.
Theorem full_match r s : matches r s = true <-> lang r s.
Proof.
  revert r. induction s; intro r; cbn.
  - apply empty_correct.
  - rewrite IHs. apply derivative.
Qed.
End Pattern.

Module Sets.
Definition pred (A : Type) := A -> option bool.
Definition union {A} (p q : pred A) : pred A := fun x =>
  match p x with Some false => q x | b => b end.
Definition inter {A} (p q : pred A) : pred A := fun x =>
  match p x with Some true => q x | b => b end.
Definition diff {A} (p q : pred A) : pred A :=
  inter p (fun x => option_map negb (q x)).
Section Logic.
Context {A : Type} (p q : pred A) (x : A).
Lemma union_true : union p q x = Some true <->
  p x = Some true \/ (p x = Some false /\ q x = Some true).
Proof. unfold union. destruct (p x) as [[]|]; intuition congruence. Qed.
Lemma inter_true : inter p q x = Some true <->
  p x = Some true /\ q x = Some true.
Proof. unfold inter. destruct (p x) as [[]|]; intuition congruence. Qed.
Lemma diff_true : diff p q x = Some true <->
  p x = Some true /\ q x = Some false.
Proof. unfold diff, inter. destruct (p x) as [[]|], (q x) as [[]|]; cbn; intuition congruence. Qed.
End Logic.
End Sets.


Module Chance.
(* A weighted binary decision tree. Each internal node represents a fresh
   choice. A reused binding is fixed for the remainder of its branch. *)
Inductive tree := Leaf (answer : bool) | Invalid
  | Fork (leftWeight rightWeight : positive) (l r : tree).
Definition mix (u v : positive) (a b : nat * nat) :=
  let '(i,j) := a in let '(k,l) := b in
  (Pos.to_nat u * i * l + Pos.to_nat v * k * j,
   (Pos.to_nat u + Pos.to_nat v) * j * l).
Fixpoint count t : option (nat * nat) :=
  match t with
  | Invalid => None
  | Leaf b => Some (if b then 1 else 0,1)
  | Fork u v a b =>
      match count a, count b with
      | Some p, Some q => Some (mix u v p q)
      | _,_ => None end
  end.
Fixpoint total t :=
  match t with
  | Invalid => False | Leaf _ => True
  | Fork _ _ a b => total a /\ total b end.
Theorem exact_paths t : total t <-> exists p, count t = Some p.
Proof.
  induction t; cbn.
  - split; eauto.
  - split; [tauto|intros [? E]; discriminate].
  - rewrite IHt1, IHt2. split.
    + intros [[p ->] [q ->]]. eauto.
    + destruct (count t1), (count t2); intros [? E]; try discriminate; eauto.
Qed.
Theorem count_bounds t i j : count t = Some (i,j) -> 0 < j /\ i <= j.
Proof.
  revert i j. induction t; intros i j E; cbn in E; try discriminate.
  - destruct answer; inversion E; lia.
  - destruct (count t1) as [[a b]|] eqn:L; try discriminate.
    destruct (count t2) as [[c d]|] eqn:R; try discriminate.
    specialize (IHt1 a b eq_refl). specialize (IHt2 c d eq_refl).
    pose proof (Pos2Nat.is_pos leftWeight). pose proof (Pos2Nat.is_pos rightWeight).
    inversion E; subst. cbn. split; [nia|].
    rewrite Nat.mul_add_distr_r, Nat.mul_add_distr_r.
    apply Nat.add_le_mono.
    + apply Nat.mul_le_mono_r. apply Nat.mul_le_mono_l. lia.
    + rewrite (Nat.mul_comm (Pos.to_nat rightWeight * b)), Nat.mul_assoc.
      replace (d * Pos.to_nat rightWeight) with (Pos.to_nat rightWeight * d) by nia.
      apply Nat.mul_le_mono_r. apply Nat.mul_le_mono_l. lia.
Qed.
Definition odds t : option Qc :=
  match count t with
  | None => None
  | Some (n,d) => Some (Q2Qc (Z.of_nat n # Pos.of_nat d)) end.
Theorem odds_ratio t q : odds t = Some q ->
  exists n d, count t = Some (n,d) /\ 0 < d /\ n <= d /\
    (q == (Z.of_nat n # Pos.of_nat d))%Q.
Proof.
  unfold odds. destruct (count t) as [[n d]|] eqn:E; try discriminate.
  intro H. inversion H; subst. exists n,d.
  destruct (count_bounds t E). repeat split; auto. apply Qred_correct.
Qed.
Example half : odds (Fork 1 1 (Leaf true) (Leaf false)) = Some (Q2Qc (1 # 2)).
Proof. reflexivity. Qed.
Example failing_path : odds (Fork 5 95 Invalid (Leaf true)) = None.
Proof. reflexivity. Qed.
End Chance.


(* Numerical and aggregate operations over erased, untyped values. *)
Inductive datum :=
| Int (x : Z) | Truth (b : bool) | Float (x : spec_float) | Ratio (q : Qc)
| Rune (c : nat) | Str (s : list nat) | Enum (id variant : nat)
| Array (xs : list datum) | RecordData (fields : list (nat * datum))
| FamilyData (tag : nat) (x : Z) | Unit.
Definition sort := datum -> Prop.
Definition ints : sort := fun v => exists z, v = Int z.
Definition bools : sort := fun v => exists b, v = Truth b.
Definition floats : sort := fun v => exists f, v = Float f /\ valid_binary 53 1024 f = true.
Definition ratios : sort := fun v => exists q, v = Ratio q.
Definition runes : sort := fun v => exists c, v = Rune c /\ scalar c.
Definition strings : sort := fun v => exists s, v = Str s /\ Forall scalar s.
Definition vector (T : sort) : sort := fun v =>
  exists xs, v = Array xs /\ Forall T xs.
Definition hasField k (T : sort) : sort := fun v =>
  exists fs w, v = RecordData fs /\ find (fun p => Nat.eqb (fst p) k) fs = Some (k,w) /\ T w.
Definition rational_normal q :=
  (0 < QDen q)%Z /\ Z.gcd (Qnum q) (QDen q) = 1%Z.
Lemma ratio_canonical (q : Qc) : rational_normal q.
Proof.
  unfold rational_normal. split; [apply Pos2Z.is_pos|].
  apply Qred_iff. apply canon.
Qed.
Definition qop op (x y : Qc) : result datum :=
  match op with
  | Add => ok (Ratio (Qcplus x y)) | Sub => ok (Ratio (Qcminus x y))
  | Mul => ok (Ratio (Qcmult x y))
  | Div => if Qeq_bool y 0 then fail ZeroDivisor else ok (Ratio (Qcdiv x y))
  | Rem => stuck
  end.
Definition fop op (x y : spec_float) : result datum :=
  match op with
  | Add => ok (Float (add64 x y))
  | Sub => ok (Float (add64 x (SFopp y)))
  | Mul => ok (Float (mul64 x y))
  | Div => ok (Float (div64 x y))
  | Rem => stuck
  end.
Inductive comparisonOp := Equal | Unequal | Less | Greater | AtMost | AtLeast.
Definition cmp (op : comparisonOp) (c : option comparison) :=
  match op,c with
  | Equal,Some Eq | Less,Some Lt | Greater,Some Gt
  | AtMost,Some Lt | AtMost,Some Eq | AtLeast,Some Gt | AtLeast,Some Eq => true
  | Unequal,Some Eq => false | Unequal,_ => true | _,_ => false
  end.
Fixpoint lexCompare (a b : list nat) :=
  match a,b with
  | [],[] => Eq | [],_ => Lt | _,[] => Gt
  | x::xs,y::ys => match Nat.compare x y with Eq => lexCompare xs ys | z => z end
  end.
Definition inBounds {A} (xs : list A) (i : Z) (f : A -> datum) : result datum :=
  if Z.ltb i 0 then fail BadIndex else
  match nth_error xs (Z.to_nat i) with Some v => ok (f v) | _ => fail BadIndex end.
Inductive pairOp := NumOp (op : arith) | Compare (op : comparisonOp) | Index | Cons
| ComputeBy (f : datum -> datum -> result datum)
| PrependField (id : nat) | CompareBy (op : comparisonOp) (ord : datum -> datum -> option comparison).
Definition pairEval op x y : result datum :=
  match op, x, y with
  | NumOp a, Int i, Int j =>
    match calc a (I i) (I j) with
    | ok (I z) => ok (Int z) | fail f => fail f | _ => stuck end
  | NumOp a, Float i, Float j => fop a i j
  | NumOp a, Ratio i, Ratio j => qop a i j
  | Compare a, Int i, Int j => ok (Truth (cmp a (Some (Z.compare i j))))
  | Compare a, Truth i, Truth j => ok (Truth (cmp a (Some (Bool.compare i j))))
  | Compare a, Float i, Float j => ok (Truth (cmp a (SFcompare i j)))
  | Compare a, Ratio i, Ratio j => ok (Truth (cmp a (Some (Qccompare i j))))
  | Compare a, Rune i, Rune j => ok (Truth (cmp a (Some (Nat.compare i j))))
  | Compare a, Str i, Str j => ok (Truth (cmp a (Some (lexCompare i j))))
  | Index, Array xs, Int i => inBounds xs i (fun v => v)
  | Index, Str s, Int i => inBounds s i Rune
  | ComputeBy f,v,w => f v w
  | PrependField i,v,RecordData fs => ok (RecordData ((i,v)::fs))
  | CompareBy op c,v,w => ok (Truth (cmp op (c v w)))
  | Cons, v, Array xs => ok (Array (v::xs))
  | _,_,_ => stuck
  end.
Inductive signature2 : pairOp -> sort -> sort -> sort -> Prop :=
| IntArith a : signature2 (NumOp a) ints ints ints
| RatArith a : a <> Rem -> signature2 (NumOp a) ratios ratios ratios
| FloatArith a : a <> Rem -> signature2 (NumOp a) floats floats floats
| IntCmp a : signature2 (Compare a) ints ints bools
| RatCmp a : signature2 (Compare a) ratios ratios bools
| FloatCmp a : signature2 (Compare a) floats floats bools
| BoolCmp a : signature2 (Compare a) bools bools bools
| RuneCmp a : signature2 (Compare a) runes runes bools
| StrCmp a : signature2 (Compare a) strings strings bools
| ReadRune : signature2 Index strings ints runes
| ReadItem T : signature2 Index (vector T) ints T
| AddItem T : signature2 Cons T (vector T) (vector T)
| RecordItem i (A B C : sort) :
    (forall x y, A x -> B y -> safe C (pairEval (PrependField i) x y)) ->
    signature2 (PrependField i) A B C
| Computation f (A B C : sort) :
    (forall x y, A x -> B y -> safe C (f x y)) ->
    signature2 (ComputeBy f) A B C
| Structural op c A B : signature2 (CompareBy op c) A B bools.
Lemma index_safe {A} (T : A -> Prop) xs i (f : A -> datum) (P : sort) :
  Forall T xs -> (forall v, T v -> P (f v)) -> safe P (inBounds xs i f).
Proof.
  intros F H. unfold inBounds. destruct (Z.ltb i 0); [exact Logic.I|].
  destruct (nth_error xs (Z.to_nat i)) eqn:E; [|exact Logic.I].
  apply H. rewrite Forall_forall in F. apply F. eapply nth_error_In; eauto.
Qed.
Theorem pair_safe op A D R x y :
  signature2 op A D R -> A x -> D y -> safe R (pairEval op x y).
Proof.
  intros T. destruct T.
  - intros [i ->] [j ->]. destruct a; cbn; try destruct (Z.eqb j 0);
      cbn; unfold ints; eauto.
  - intros [i ->] [j ->]. destruct a; try contradiction; cbn;
      try destruct (Qeq_bool j 0); cbn; unfold ratios; eauto.
  - intros [i [-> I]] [j [-> J]]. destruct a; try contradiction;
      eexists; split; try reflexivity; first [apply add_valid | apply mul_valid | apply div_valid].
  - intros [i ->] [j ->]. eexists; reflexivity.
  - intros [i ->] [j ->]. eexists; reflexivity.
  - intros [i [-> _]] [j [-> _]]. eexists; reflexivity.
  - intros [i ->] [j ->]. eexists; reflexivity.
  - intros [i [-> _]] [j [-> _]]. eexists; reflexivity.
  - intros [i [-> _]] [j [-> _]]. eexists; reflexivity.
  - intros [s [-> H]] [i ->]. eapply index_safe; [exact H|].
    intros v V. exists v. auto.
  - intros [s [-> H]] [i ->]. eapply index_safe; eauto.
  - intros V [xs [-> F]]. exists (x::xs). split; [reflexivity|constructor; auto].
  - exact (H x y).
  - exact (H x y).
  - intros. eexists;reflexivity.
Qed.

Inductive unary :=
| Project (f : datum -> result datum)
| Minus | Not | ToQ | Matches (r : Pattern.regex)
| Field (k : nat) | Member (p : Sets.pred datum)
| Finalize (p : Sets.pred datum) (repair : option (datum -> option datum)).
Definition refine p (A : sort) : sort := fun v => A v /\ p v = Some true.
Definition finalize (p : Sets.pred datum) (repair : option (datum -> option datum)) x :=
  match p x with
  | Some true => ok x | None => fail PredicateFailed
  | Some false =>
    match repair with
    | None => stuck
    | Some f =>
      match f x with
      | None => fail CorrectionFailed
      | Some y => match p y with
        | Some true => ok y | Some false => fail CorrectionFailed
        | None => fail PredicateFailed end
      end
    end
  end.
Definition unaryEval op x : result datum :=
  match op,x with
  | Project f,v => f v
  | Minus,Int z => ok (Int (-z))
  | Minus,Ratio q => ok (Ratio (Qcopp q))
  | Minus,Float f => ok (Float (SFopp f))
  | Not,Truth b => ok (Truth (negb b))
  | ToQ,Int z => ok (Ratio (Q2Qc (inject_Z z)))
  | Matches r,Str s => ok (Truth (Pattern.matches r s))
  | Field k,RecordData fs =>
      match find (fun p => Nat.eqb (fst p) k) fs with
      | Some (_,v) => ok v | None => stuck end
  | Member p,v =>
      match p v with Some b => ok (Truth b) | None => fail PredicateFailed end
  | Finalize p f,v => finalize p f v
  | _,_ => stuck
  end.
Inductive signature1 : unary -> sort -> sort -> Prop :=
| Projection f (A B : sort) : (forall x, A x -> safe B (f x)) -> signature1 (Project f) A B
| IntMinus : signature1 Minus ints ints
| RatMinus : signature1 Minus ratios ratios
| FloatMinus : signature1 Minus floats floats
| BoolNot : signature1 Not bools bools
| AsRatio : signature1 ToQ ints ratios
| MatchString r : signature1 (Matches r) strings bools
| SelectField k A : signature1 (Field k) (hasField k A) A
| Membership p A : signature1 (Member p) A bools
| StrictCheck p (A : sort) : (forall v, A v -> p v = Some true) ->
    signature1 (Finalize p None) A (refine p A)
| Correction p f (A : sort) :
    (forall x y, A x -> p x = Some false -> f x = Some y -> A y) ->
    signature1 (Finalize p (Some f)) A (refine p A).
Theorem unary_safe op A R x :
  signature1 op A R -> A x -> safe R (unaryEval op x).
Proof.
  intros T. destruct T.
  - exact (H x).
  - intros [z ->]. eexists; reflexivity.
  - intros [z ->]. eexists; reflexivity.
  - intros [z [-> V]]. eexists; split; [reflexivity|apply opp_valid;assumption].
  - intros [z ->]. eexists; reflexivity.
  - intros [z ->]. eexists; reflexivity.
  - intros [s [-> _]]. eexists; reflexivity.
  - intros [fs [w [-> [E W]]]]. cbn. rewrite E. exact W.
  - intro. cbn. destruct (p x); cbn; unfold bools; eauto.
  - intro V. cbn. unfold finalize. rewrite (H x V). split; auto.
  - intro V. cbn. unfold finalize. destruct (p x) as [[]|] eqn:E.
    + split; auto.
    + destruct (f x) as [y|] eqn:F; [|exact Logic.I].
      destruct (p y) as [[]|] eqn:Y; [split; eauto|exact Logic.I|exact Logic.I].
    + exact Logic.I.
Qed.

(* A finite weighted domain is represented by a list of tickets. Distinct
   values have one ticket each unless an explicit weight supplies more. *)
Definition choose (xs : list datum) (seed : nat) :=
  nth_error xs (seed mod length xs).
Theorem choice_valid (A : sort) xs seed :
  xs <> [] -> Forall A xs -> exists x, choose xs seed = Some x /\ A x.
Proof.
  intros N F. unfold choose. destruct (nth_error xs (seed mod length xs)) eqn:E.
  - eexists. split; [reflexivity|]. rewrite Forall_forall in F.
    apply F. eapply nth_error_In; exact E.
  - apply nth_error_None in E. assert (length xs <> 0) by
       (destruct xs; cbn; congruence).
    pose proof (Nat.mod_upper_bound seed _ H). lia.
Qed.
Definition tickets (xs : list (datum * positive)) :=
  flat_map (fun p => repeat (fst p) (Pos.to_nat (snd p))) xs.
Lemma ticket_membership xs v :
  In v (tickets xs) <-> exists w, In (v,w) xs.
Proof.
  unfold tickets. rewrite in_flat_map. split.
  - intros [[x w] [M E]]. cbn in E. apply repeat_spec in E. subst. eauto.
  - intros [w M]. exists (v,w). split; auto. cbn.
    pose proof (Pos2Nat.is_pos w). destruct (Pos.to_nat w); [lia|]. cbn. auto.
Qed.

