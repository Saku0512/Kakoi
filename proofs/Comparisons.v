(* Static, recursive shape compatibility is decided before looking at
   payloads. Record descriptors use field IDs in canonical name order. *)
From Coq Require Import List Arith Bool ZArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language.
Import ListNotations.
Set Implicit Arguments.

Inductive scalarType := Integer | Boolean | Fraction | OrderedFloat | Character | Textual.
Inductive shape :=
| Atom (name : option nat) (t : scalarType)
| EnumOf (name : option nat) (definition : nat)
| ArrayOf (name : option nat) (element : shape)
| StructOf (name : option nat) (fields : shape)
| Last | Field (label : nat) (kind rest : shape).
Definition sameName a b :=
  match a,b with Some i,Some j => Nat.eqb i j | _,_ => true end.
Definition intPayload v :=
  match v with Int i | FamilyData _ i => Some i | _ => None end.
Definition scalarDomain t : sort :=
  match t with
  | Integer => fun v => exists i, intPayload v = Some i
  | Boolean => bools | Fraction => ratios | Character => runes | Textual => strings
  | OrderedFloat => fun v => exists f, v = Float f /\ f <> S754_nan end.
Definition record : sort := fun v => exists fs, v = RecordData fs.
Fixpoint domain s : sort :=
  match s with
  | Atom _ t => scalarDomain t
  | EnumOf _ e => fun v => exists i, v = Enum e i
  | ArrayOf _ t => vector (domain t)
  | StructOf _ fs => fun v => record v /\ domain fs v
  | Last => record
  | Field id t tail => fun v => hasField id (domain t) v /\ domain tail v end.

Definition comparator := datum -> datum -> option comparison.
Definition compareScalar t : comparator := fun x y =>
  match t,x,y with
  | Integer,_,_ =>
    match intPayload x,intPayload y with
    | Some i,Some j => Some (Z.compare i j) | _,_ => None end
  | Boolean,Truth i,Truth j => Some (Bool.compare i j)
  | Fraction,Ratio i,Ratio j => Some (Qccompare i j)
  | OrderedFloat,Float i,Float j => SFcompare i j
  | Character,Rune i,Rune j => Some (Nat.compare i j)
  | Textual,Str i,Str j => Some (lexCompare i j)
  | _,_,_ => None end.
Definition compareEnum : comparator := fun x y =>
  match x,y with Enum _ a,Enum _ b => Some (Nat.compare a b) | _,_ => None end.
Fixpoint compareList (c : comparator) xs ys :=
  match xs,ys with
  | [],[] => Some Eq | [],_ => Some Lt | _,[] => Some Gt
  | a::l,b::r => match c a b with Some Eq => compareList c l r | z => z end end.
Definition compareArray (c : comparator) : comparator := fun x y =>
  match x,y with Array a,Array b => compareList c a b | _,_ => None end.
Definition field id x :=
  match x with RecordData fs => option_map snd (find (fun f => Nat.eqb (fst f) id) fs)
  | _ => None end.
Definition compareFields id (c rest : comparator) : comparator := fun x y =>
  match field id x,field id y with
  | Some a,Some b => match c a b with Some Eq => rest x y | z => z end
  | _,_ => None end.
Definition scalarDec (a b : scalarType) : {a=b}+{a<>b}. decide equality. Defined.
Fixpoint make (ordering : bool) a b : option comparator :=
  match a,b with
  | Atom n s,Atom m t =>
    if sameName n m then if scalarDec s t then Some (compareScalar s) else None else None
  | EnumOf n i,EnumOf m j =>
    if negb ordering && sameName n m && Nat.eqb i j then Some compareEnum else None
  | ArrayOf n s,ArrayOf m t =>
    if sameName n m then option_map compareArray (make ordering s t) else None
  | StructOf n s,StructOf m t =>
    if negb ordering && sameName n m then make false s t else None
  | Last,Last => if ordering then None else Some (fun _ _ => Some Eq)
  | Field id s xs,Field tag t ys =>
    if negb ordering && Nat.eqb id tag then
      match make false s t,make false xs ys with
      | Some c,Some d => Some (compareFields id c d) | _,_ => None end
    else None
  | _,_ => None end.
Definition total (c : comparator) (A B : sort) :=
  forall x y, A x -> B y -> exists o, c x y = Some o.
Lemma total_scalar t : total (compareScalar t) (scalarDomain t) (scalarDomain t).
Proof.
  intros x y. destruct t.
  - intros [i X] [j Y]. cbn [compareScalar]. rewrite X,Y. eauto.
  - intros [i ->] [j ->]. eexists; reflexivity.
  - intros [i ->] [j ->]. eexists; reflexivity.
  - intros [i [-> I]] [j [-> J]]. destruct i,j; try contradiction; eexists; reflexivity.
  - intros [i [-> _]] [j [-> _]]. eexists; reflexivity.
  - intros [i [-> _]] [j [-> _]]. eexists; reflexivity.
Qed.
Lemma total_array c A B : total c A B -> total (compareArray c) (vector A) (vector B).
Proof.
  intros T x y [xs [-> X]] [ys [-> Y]]. cbn [compareArray].
  revert ys Y. induction X; intros ys Y; inversion Y; subst; cbn; try (eexists; reflexivity).
  match goal with Hx : A ?u, Hy : B ?v |- _ => destruct (T u v Hx Hy) as [o E] end.
  rewrite E. destruct o; eauto.
Qed.
Lemma field_found i A x : hasField i A x -> exists v, field i x = Some v /\ A v.
Proof.
  intros [fs [v [-> [F V]]]]. exists v. cbn [field]. rewrite F. auto.
Qed.
Theorem total_comparison ordering a b c :
  make ordering a b = Some c -> total c (domain a) (domain b).
Proof.
  revert ordering b c.
  induction a; intros ord b c E; destruct b; cbn [make] in E; try discriminate.
  - destruct (sameName _ _); try discriminate. destruct scalarDec; inversion E; subst.
    apply total_scalar.
  - destruct (_ && _); inversion E; subst. intros x y [i ->] [j ->]. eexists; reflexivity.
  - destruct (sameName _ _); try discriminate. destruct (make _ _ _) eqn:M; inversion E; subst.
    apply total_array. eapply IHa; eauto.
  - destruct (_ && _); try discriminate. intros x y [_ X] [_ Y]. eapply IHa; eauto.
  - destruct ord; inversion E; subst. intros x y _ _. eexists; reflexivity.
  - destruct (_ && _) eqn:L; try discriminate. apply andb_true_iff in L as [_ L].
    apply Nat.eqb_eq in L. subst. destruct (make false a1 _) eqn:M; try discriminate.
    destruct (make false a2 _) eqn:N; inversion E; subst.
    intros x y [X U] [Y V]. destruct (@field_found _ _ _ X) as [i [I A]].
    destruct (@field_found _ _ _ Y) as [j [J B]].
    unfold compareFields. rewrite I,J.
    destruct (IHa1 _ _ _ M _ _ A B) as [o ->]. destruct o; [exact (IHa2 _ _ _ N _ _ U V)|eexists; reflexivity|eexists; reflexivity].
Qed.
Definition event (c : comparator) op : Sets.pred datum := fun v =>
  match v with
  | Array [x;y] => option_map (fun o => cmp op (Some o)) (c x y)
  | _ => None end.
Theorem evaluated_comparison ord a b c op x y :
  make ord a b = Some c -> domain a x -> domain b y ->
  exists answer, event c op (Array [x;y]) = Some answer.
Proof.
  intros C X Y. destruct (@total_comparison ord a b c C x y X Y) as [o O].
  cbn [event]. rewrite O. eexists; reflexivity.
Qed.
Example incompatible_empty_arrays :
  make false (ArrayOf None (Atom (Some 1) Integer))
             (ArrayOf None (Atom (Some 2) Integer)) = None.
Proof. reflexivity. Qed.
Example unsorted_record_equality :
  let r := Field 1 (Atom None Integer) (Field 2 (Atom None Integer) Last) in
  match make false (StructOf None r) (StructOf None r) with
  | Some c => c (RecordData [(1,Int 8);(2,Int 3)]) (RecordData [(2,Int 3);(1,Int 8)])
  | None => None end = Some Eq.
Proof. reflexivity. Qed.

Definition requiresOrder op :=
  match op with Equal | Unequal => false | _ => true end.
Definition compareExpr a b op l r :=
  match make (requiresOrder op) a b with
  | None => None
  | Some c => Some (Apply (Member (event c op))
      (Combine Cons (Observed l)
        (Combine Cons (Observed r) (Literal (Array []))))) end.
Definition anyValue : sort := fun _ => True.
Theorem compare_typed M K J L a b op l r e :
  typed M K l (domain a) J -> typed M J r (domain b) L ->
  compareExpr a b op l r = Some e -> typed M K e bools L.
Proof.
  intros X Y. unfold compareExpr. destruct (make _ _ _) eqn:C; inversion 1; subst.
  eapply Prefix with (A:=vector anyValue); [|apply Membership].
  eapply Infix with (A:=anyValue) (B:=vector anyValue) (J:=J); [| |apply AddItem].
  - apply Observe. eapply Relax; [exact X|intros; exact Logic.I|auto].
  - eapply Infix with (A:=anyValue) (B:=vector anyValue) (J:=L); [| |apply AddItem].
    + apply Observe. eapply Relax; [exact Y|intros;exact Logic.I|auto].
    + apply Value. exists []. auto.
Qed.
Example unordered_records :
  compareExpr (StructOf None Last) (StructOf None Last) Less
    (Literal (RecordData [])) (Literal (RecordData [])) = None.
Proof. reflexivity. Qed.
