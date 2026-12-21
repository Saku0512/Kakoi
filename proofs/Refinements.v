(* Declaration validation and membership after lexical resolution. *)
From Coq Require Import List Bool Arith Lia ZArith Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime FamilyCheck Actions Calls Language.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

(* A topological numbering is a finite certificate. Source order is irrelevant.
   Transition edges are not value dependencies. *)
Inductive description :=
| Primitive (p : Sets.pred datum)
| Reference (id : nat)
| Union (l r : description) | Intersection (l r : description)
| Difference (l r : description)
| Elements (element : description)
| FieldOf (field : nat) (fieldType : description)
| Where (base : description) (dependencies : list nat) (p : Sets.pred datum).
Fixpoint dependencies d :=
  match d with
  | Primitive _ => []
  | Reference x => [x]
  | Union l r | Intersection l r | Difference l r => dependencies l ++ dependencies r
  | Elements t | FieldOf _ t => dependencies t
  | Where t ds _ => dependencies t ++ ds end.
Definition registry := list description.
Definition dependency (ds : registry) x y :=
  exists d, nth_error ds x = Some d /\ In y (dependencies d).
Definition ranked (ds : registry) (rank : nat -> nat) :=
  forallb (fun x =>
    match nth_error ds x with
    | Some d => forallb (fun y => (y <? length ds) && (rank y <? rank x)) (dependencies d)
    | None => false end) (seq 0 (length ds)).
Inductive reaches (ds : registry) : nat -> nat -> Prop :=
| Direct x y : dependency ds x y -> reaches ds x y
| Indirect x y z : dependency ds x y -> reaches ds y z -> reaches ds x z.
Theorem dependency_bound ds rank x y :
  ranked ds rank = true -> dependency ds x y ->
  y < length ds /\ rank y < rank x.
Proof.
  unfold ranked. rewrite forallb_forall. intros H [d [E Y]].
  assert (X : In x (seq 0 (length ds))).
  { apply in_seq. cbn. split; [lia|]. apply nth_error_Some. congruence. }
  specialize (H x X). rewrite E in H. rewrite forallb_forall in H.
  specialize (H y Y). now rewrite andb_true_iff,!Nat.ltb_lt in H.
Qed.
Lemma decreasing ds rank x y : ranked ds rank = true ->
  reaches ds x y -> rank y < rank x.
Proof.
  intros C R. induction R; destruct (dependency_bound _ C H); lia.
Qed.
Theorem no_dependency_cycle ds rank :
  ranked ds rank = true -> forall x, ~ reaches ds x x.
Proof. intros C x E. pose proof (decreasing _ C E). lia. Qed.

Fixpoint every (p : Sets.pred datum) xs :=
  match xs with
  | [] => Some true
  | v::tail => match p v with Some true => every p tail | other => other end end.
Lemma every_exact p xs : every p xs = Some true <->
  Forall (fun v => p v = Some true) xs.
Proof.
  induction xs as [|x xs IH]; [split; auto|]. cbn. rewrite Forall_cons_iff.
  destruct (p x) as [[|]|]; intuition congruence.
Qed.
Fixpoint interpret (env : nat -> Sets.pred datum) d : Sets.pred datum :=
  match d with
  | Primitive p => p | Reference i => env i
  | Union l r => Sets.union (interpret env l) (interpret env r)
  | Intersection l r => Sets.inter (interpret env l) (interpret env r)
  | Difference l r => Sets.diff (interpret env l) (interpret env r)
  | Elements t => fun v =>
    match v with Array xs => every (interpret env t) xs | _ => Some false end
  | FieldOf i t => fun v =>
    match v with
    | RecordData fs => match find (fun f => Nat.eqb (fst f) i) fs with
      | Some (_,w) => interpret env t w | None => Some false end
    | _ => Some false end
  | Where t _ p => Sets.inter (interpret env t) p end.
Definition allEqualOn (l r : nat -> Sets.pred datum) ids :=
  forall i, In i ids -> forall v, l i v = r i v.
Lemma every_ext p q xs : (forall v, p v = q v) -> every p xs = every q xs.
Proof.
  intro H. induction xs; [reflexivity|]. cbn. rewrite H, IHxs. reflexivity.
Qed.
Lemma same_meaning l r d :
  allEqualOn l r (dependencies d) -> forall v, interpret l d v = interpret r d v.
Proof.
  induction d; cbn; intros H v; try reflexivity.
  - apply H. now left.
  - unfold Sets.union. rewrite IHd1, IHd2; auto; intros i X; apply H; apply in_or_app; auto.
  - unfold Sets.inter. rewrite IHd1, IHd2; auto; intros i X; apply H; apply in_or_app; auto.
  - unfold Sets.diff, Sets.inter. rewrite IHd1, IHd2; auto; intros i X; apply H; apply in_or_app; auto.
  - destruct v; try reflexivity. apply every_ext. auto.
  - destruct v; try reflexivity. destruct (find _ _) as [[i x]|]; auto.
  - unfold Sets.inter. rewrite IHd; auto. intros i X. apply H. apply in_or_app. auto.
Qed.
Fixpoint resolveAt (ds : registry) fuel x : Sets.pred datum :=
  match fuel,nth_error ds x with
  | S n,Some d => interpret (resolveAt ds n) d
  | _,_ => fun _ => None end.
Lemma sufficient_fuel ds rank : ranked ds rank = true ->
  forall a b x, rank x < a -> rank x < b ->
    forall v, resolveAt ds a x v = resolveAt ds b x v.
Proof.
  intro C. induction a as [|a IH]; intros [|b] x X Y v; try lia.
  cbn. destruct (nth_error ds x) as [d|] eqn:E; [|reflexivity].
  apply same_meaning. intros i I w.
  assert (D : dependency ds x i) by (exists d; auto).
  destruct (dependency_bound _ C D). apply IH; lia.
Qed.
Theorem unfold_checked ds rank :
  ranked ds rank = true -> forall x d, nth_error ds x = Some d ->
  forall v, resolveAt ds (S (rank x)) x v =
            interpret (fun y => resolveAt ds (S (rank y)) y) d v.
Proof.
  intros C x d E v. cbn. rewrite E. apply same_meaning. intros y Y z.
  assert (D : dependency ds x y) by (exists d;auto).
  destruct (dependency_bound _ C D).
  apply (@sufficient_fuel ds rank C (rank x) (S (rank y)) y); lia.
Qed.

(* Keys are canonical structural descriptions after literal decoding and
   field ordering. Removing the outer name cannot erase a nested name. *)
Inductive key :=
| Scalar (primitive : nat)
| Nominal (id : nat)
| Refined (base : key) (constraints : list nat)
| ArrayOf (element : key)
| RecordEnd
| RecordField (id : nat) (field rest : key).
Definition keyDec (a b : key) : {a=b}+{a<>b}.
Proof. decide equality; try apply Nat.eq_dec. apply list_eq_dec,Nat.eq_dec. Defined.
Record descriptor := Desc { outer : option nat ; structure : key }.
Definition removeName t := Desc None (structure t).
Definition assignable x y :=
  Source.namesOK (outer x) (outer y) &&
    (if keyDec (structure x) (structure y) then true else false).
Theorem invariant_shape x y : assignable x y = true ->
  compatible (outer x) (outer y) /\ structure x = structure y.
Proof.
  unfold assignable. rewrite andb_true_iff. intros [N S].
  split; [apply Source.names_sound; exact N|]. destruct keyDec; congruence.
Qed.
Theorem nested_invariance a b i j :
  assignable (Desc i (ArrayOf a)) (Desc j (ArrayOf b)) = true -> a=b.
Proof. intro H. apply invariant_shape in H as [_ E]. now inversion E. Qed.
Theorem stripping_preserves_components t : structure (removeName t) = structure t.
Proof. reflexivity. Qed.

(* Evidence for a strict write concerns the actual incoming domain, even
   when the nominal identity of the source and target already agrees. *)
Inductive policy := Strict | Repair (f : datum -> option datum).
Definition finish p policy e :=
  Apply (Finalize p (match policy with Strict => None | Repair f => Some f end)) e.
Inductive allowed (raw : sort) (p : Sets.pred datum) : policy -> Prop :=
| Proven : (forall v, raw v -> p v = Some true) -> allowed raw p Strict
| Correct f : (forall x y, raw x -> p x = Some false -> f x = Some y -> raw y) ->
    allowed raw p (Repair f).
Definition writes (M : module) K e src dst raw p action J :=
  assignable src dst = true /\ typed M K e raw J /\ allowed raw p action.
Theorem write_compiles M K e src dst raw p action J :
  writes M K e src dst raw p action J ->
  compatible (outer src) (outer dst) /\ structure src = structure dst /\
  typed M K (finish p action e) (refine p raw) J.
Proof.
  intros [C [T W]]. destruct (invariant_shape _ _ C) as [A B].
  split; [assumption|]. split; [assumption|].
  eapply Prefix; [exact T|]. destruct W; constructor; assumption.
Qed.
Corollary guarded_write M K x A test :
  holdsAt K x A ->
  typed M (guarded K x test true)
    (finish test Strict (ReadVar x)) (refine test (refine test A))
    (guarded K x test true).
Proof.
  intro H. eapply Prefix; [apply Lookup, narrow; exact H|].
  apply StrictCheck. intros v [_ E]. exact E.
Qed.

Definition integerRange a b : Sets.pred datum := fun v =>
  match v with Int z => Some ((a <=? z) && (z <=? b))%Z | _ => Some false end.
Definition boundedInt a b := refine (integerRange a b) ints.
Lemma in_range a b z : boundedInt a b (Int z) <-> (a <= z <= b)%Z.
Proof.
  unfold boundedInt,refine,integerRange. rewrite <- !Z.leb_le, <- andb_true_iff.
  split; [intros [_ E]; congruence|intros; split; [exists z;reflexivity|congruence]].
Qed.
Open Scope Z_scope.
Definition minimum4 a b c d := Z.min (Z.min a b) (Z.min c d).
Definition maximum4 a b c d := Z.max (Z.max a b) (Z.max c d).
Theorem product_bounds a b c d x y : a <= x <= b -> c <= y <= d ->
  minimum4 (a*c) (a*d) (b*c) (b*d) <= x*y <=
  maximum4 (a*c) (a*d) (b*c) (b*d).
Proof.
  intros X Y. unfold minimum4, maximum4.
  destruct (Z_le_dec 0 y), (Z_le_dec 0 a), (Z_le_dec 0 b); nia.
Qed.
Definition wrapAction a b (v : datum) :=
  match v with Int x => Some (Int (Intervals.wrap a b x)) | _ => None end.
Theorem wrap_checked a b : a <= b ->
  allowed ints (integerRange a b) (Repair (wrapAction a b)) /\
  forall z, boundedInt a b (Int (Intervals.wrap a b z)).
Proof.
  intro H. split.
  - constructor. intros x y [z ->] _ E. inversion E. eexists. reflexivity.
  - intro z. apply in_range,Intervals.wrap_range; assumption.
Qed.
Close Scope Z_scope.

Definition byteCount c :=
  if c <? 128 then 1 else if c <? 2048 then 2 else if (Z.of_nat c <? 65536)%Z then 3 else 4.
Definition utf8length cs := fold_right (fun c n => byteCount c + n) 0 cs.
Definition textRule bytes len (chars : nat -> bool) regex : Sets.pred datum :=
  fun v => match v with
  | Str cs => Some ((utf8length cs =? bytes) && forallb chars cs &&
                     (length cs =? len) && Pattern.matches regex cs)
  | _ => Some false end.
Theorem checked_text b l c r s :
  textRule b l c r (Str s) = Some true <->
  utf8length s = b /\ (forall x, In x s -> c x = true) /\
  length s = l /\ Pattern.lang r s.
Proof.
  unfold textRule. rewrite <- Pattern.full_match.
  rewrite <- (forallb_forall c s), <- !Nat.eqb_eq, <- !andb_true_iff.
  rewrite !andb_assoc. split; congruence.
Qed.
Example nested_names_remain_distinct :
  assignable (removeName (Desc (Some 5) (ArrayOf (Nominal 1))))
             (Desc None (ArrayOf (Nominal 2))) = false.
Proof. reflexivity. Qed.
Example forward_reference :
  ranked [Elements (Reference 1);Primitive (integerRange 1 2)] (fun x => 1-x) = true.
Proof. reflexivity. Qed.
Example cyclic_types_rejected :
  forall rank, ranked [Difference (Primitive (integerRange 0 1)) (Reference 0)] rank = false.
Proof. intro rank. change ((rank 0 <? rank 0) && true && true = false). now rewrite Nat.ltb_irrefl. Qed.
