(* Declarative typing for the resolved syntax. No rule appeals to
   infer, inferArgs, checkFlow or checkModule. Certified operators are
   abstract here. Their implementations are justified by infer_sound. *)
From Coq Require Import List Bool Arith ZArith Lia.
Require Import Kakoi Domains Paths Runtime Actions Calls Language Spans ModuleCheck.
Import ListNotations.
Open Scope nat_scope.
Definition signature op a b r : Prop :=
  a = b /\ match op with
  | Math _ => a = Integer /\ r = Integer
  | Rel _ => (a = Integer \/ a = Boolean \/ a = Text) /\ r = Boolean
  | Both | Either => a = Boolean /\ r = Boolean end.
Lemma bin_exact op a b r : binTy op a b = Some r <-> signature op a b r.
Proof.
  unfold signature. destruct (sameTy a b) as [->|N].
  - destruct op,b;cbn;intuition congruence.
  - split;[destruct op,a,b;cbn;congruence|tauto].
Qed.

Section Terms.
Variable fs:list proc.
Variable f:proc.
Variable live:list nat.
Fixpoint hasType e t : Prop :=
  match e with
  | Lit u v => acceptsDatum u v = true /\ u = t
  | Get i | GetView i => In i live /\ fst (atSlot f i) = t
  | Forget x => (hasType x Integer \/ exists s, hasType x (Finite s)) /\ Integer = t
  | Negate x => hasType x Integer /\ Integer = t
  | Invert x => hasType x Boolean /\ Boolean = t
  | Bin op x y => exists a b, hasType x a /\ hasType y b /\ signature op a b t
  | Belongs _ x => hasType x Integer /\ Boolean = t
  | Correct s _ x => hasType x Integer /\ Finite s = t
  | Pick s => (0 < sizeZ s)%Z /\ Finite s = t
  | MapOne u x => hasType x (src1 u) /\ dst1 u = t
  | MapTwo u x y => hasType x (srcL u) /\ hasType y (srcR u) /\ dst2 u = t
  | @Witness u _ _ | @Lottery _ u _ _ => u = t
  | ModuleCheck.Invoke id args => exists g, callee fs id = Some g /\
       hasArgs args (params g) /\ resultTy g = t end
with hasArgs es ts : Prop :=
  match es with
  | Nil => [] = ts
  | Arg x xs => exists a rest, hasType x a /\ hasArgs xs rest /\ a::rest = ts end.
Lemma expect_exact v a b t : expect v a b = Some t <-> v = Some a /\ b = t.
Proof. destruct v;cbn;[destruct sameTy|];intuition congruence. Qed.
Lemma forget_exact v t :
  (match v with Some Integer | Some (Finite _) => Some Integer | _ => None end) = Some t <->
  (v = Some Integer \/ exists s, v = Some (Finite s)) /\ Integer = t.
Proof. destruct v as [[]|];split;try discriminate;intros;intuition (try congruence;try now eauto);
  match goal with H : ex _ |- _ => destruct H;congruence end. Qed.
Theorem terms_exact :
  (forall e t, infer fs f live e = Some t <-> hasType e t) /\
  (forall es ts, inferArgs fs f live es = Some ts <-> hasArgs es ts).
Proof.
  apply terms_ind;intros;cbn [infer inferArgs hasType hasArgs].
  - destruct acceptsDatum;intuition congruence.
  - rewrite <- seen_iff. destruct (Bindings.seen _ _);intuition congruence.
  - rewrite <- seen_iff. destruct (Bindings.seen _ _);intuition congruence.
  - rewrite forget_exact. setoid_rewrite H. reflexivity.
  - rewrite expect_exact,H. reflexivity.
  - rewrite expect_exact,H. reflexivity.
  - setoid_rewrite <- H. setoid_rewrite <- H0.
    destruct (infer fs f live a) as [u|],(infer fs f live b) as [v|];
      split;try discriminate;try (intros [a' [b' [A [B C]]]];inversion A;inversion B;subst;now apply bin_exact).
    intro E. exists u,v. split;[reflexivity|split;[reflexivity|now apply bin_exact]].
  - rewrite expect_exact,H. reflexivity.
  - rewrite expect_exact,H. reflexivity.
  - rewrite <- Z.ltb_lt. destruct Z.ltb;intuition congruence.
  - rewrite expect_exact,H. reflexivity.
  - rewrite <- H,<- H0. destruct (infer fs f live x) as [a|];[|cbn [expect];intuition congruence].
    cbn [expect]. destruct sameTy;[rewrite expect_exact|];intuition congruence.
  - intuition congruence.
  - intuition congruence.
  - setoid_rewrite <- H. destruct (callee _ _) as [g|],(inferArgs _ _ _ _) as [ts|];
      try (split;[discriminate|intros [h [A [B _]]];congruence]).
    destruct list_eq_dec;split;try discriminate;try (intros [h [A [B C]]];congruence).
    intros. exists g. intuition congruence.
  - intuition congruence.
  - setoid_rewrite <- H. setoid_rewrite <- H0.
    destruct (infer _ _ _ _) as [a|],(inferArgs _ _ _ _) as [xs|];split;
      try discriminate;try (intros [u [us [A [B C]]]];congruence).
    intro E. exists a,xs. intuition congruence.
Qed.
End Terms.

Definition writable f L D i := ~In i D /\ (~In i L \/ snd (atSlot f i) = true).
Lemma writable_exact f L D i : mayWrite f L D i = true <-> writable f L D i.
Proof.
  unfold mayWrite,writable. rewrite andb_true_iff,orb_true_iff,!negb_true_iff,
    <- !not_true_iff_false,!seen_iff. reflexivity.
Qed.
Definition backEdge f L D n (target:list nat * list nat) :=
  (forall i, In i (fst target) -> i < n /\ In i L) /\
  (forall i, In i L -> n <= i \/ In i (fst target) \/ snd (atSlot f i) = true) /\
  (forall i, In i D -> n <= i \/ In i (snd target)).
Lemma edge_exact f L D n target : returnsTo f L D n target = true <-> backEdge f L D n target.
Proof.
  unfold returnsTo,backEdge. rewrite !andb_true_iff,!forallb_forall.
  setoid_rewrite andb_true_iff. repeat setoid_rewrite orb_true_iff.
  setoid_rewrite Nat.ltb_lt. setoid_rewrite Nat.leb_le.
  repeat setoid_rewrite seen_iff. intuition firstorder.
Qed.
Fixpoint validBody fs f L D post b : Prop :=
  let typeOf := hasType fs f L in let slot := fun i => fst (atSlot f i) in
  match b with
  | ExitWith e => typeOf e (resultTy f)
  | StoreIn i e k => writable f L D i /\ typeOf e (slot i) /\ validBody fs f (i::L) D post k
  | OutputLine _ es k => (exists ts, hasArgs fs f L es ts) /\ validBody fs f L D post k
  | Discard e k => (exists t, typeOf e t) /\ validBody fs f L D post k
  | Cond g y n => typeOf g Boolean /\ validBody fs f L D post y /\ validBody fs f L D post n
  | Iterate i s _ a k => writable f L D i /\ element s = slot i /\
      validBody fs f (i::L) D (Some (L,D)) a /\ validBody fs f L D post k
  | Back n => exists target, post = Some target /\ backEdge f L D n target
  | MayEnd i e r k => In i L /\ snd (atSlot f i) = true /\ writable f L D i /\
      typeOf e (candidateType r) /\ storedType r = slot i /\
      validBody fs f (removeSlot i L) (i::D) post k
  | EndLife i k => In i L /\ snd (atSlot f i) = true /\ validBody fs f (removeSlot i L) (i::D) post k
  | Relocate x i k => i <> x /\ In x L /\ writable f L D i /\ slot x = slot i /\
      validBody fs f (i::removeSlot x L) (retire f x D) post k
  | ReturnOwner x => In x L /\ slot x = resultTy f
  | PassOwner x id i k => (exists g, callee fs id = Some g /\ params g = [slot x] /\ resultTy g = slot i) /\
      i <> x /\ In x L /\ writable f L D i /\ validBody fs f (i::removeSlot x L) (retire f x D) post k
  end.
Lemma type_exact v t : isType v t = true <-> v = Some t.
Proof. split;[apply is_type|intros ->;cbn;destruct sameTy;congruence]. Qed.
Lemma opt_same {A:Type} (x y:A) : Some x = Some y <-> x = y.
Proof. intuition congruence. Qed.
Lemma present {A:Type} (o:option A) b :
  (match o with Some _ => b | None => false end) = true <->
  (exists x,o = Some x) /\ b = true.
Proof. destruct o;[firstorder eauto|split;[discriminate|intros [[x E] _];discriminate]]. Qed.
Theorem body_exact fs f L D post b :
  checkFlow fs f L D post b = true <-> validBody fs f L D post b.
Proof.
  revert L D post. induction b;intros L D post;cbn [checkFlow validBody];
    destruct (terms_exact fs f L) as [T A];
    rewrite ?present,?andb_true_iff,?type_exact,?opt_same,?negb_true_iff,?Nat.eqb_neq,
            ?seen_iff,?writable_exact,?T,?IHb,?IHb1,?IHb2;try tauto.
  - setoid_rewrite A. reflexivity.
  - setoid_rewrite T. reflexivity.
  - destruct post;[rewrite edge_exact;split;[eauto|intros [t [E W]];now inversion E;subst]|].
    split;[discriminate|intros [t [E W]];discriminate].
  - destruct (callee fs id) as [g|];[|split;[discriminate|intros [[h [E _]] _];discriminate]].
    assert (J : forall h, Some g = Some h -> params h = params g) by congruence.
    destruct (params g) as [|u [|v vs]] eqn:P;
      try (split;[discriminate|intros [[h [E [B _]]] _];congruence]).
    rewrite !andb_true_iff,!type_exact,!opt_same,negb_true_iff,Nat.eqb_neq,
      seen_iff,writable_exact,IHb.
    split.
    + intros [[[[[N W] R] U] V] B]. split;[exists g;intuition congruence|tauto].
    + intros [[h [E [U V]]] X]. inversion E;subst. intuition congruence.
Qed.

Definition validModule fs :=
  NoDup (map ident fs) /\
  (forall f, In f fs -> validBody fs f (seq 0 (length (params f))) [] None (code f)) /\
  (exists main, callee fs 0 = Some main /\ params main = [] /\ resultTy main = Nothing).
Lemma unique_exact ids : unique ids = true <-> NoDup ids.
Proof.
  unfold unique. destruct list_eq_dec as [E|N].
  - split;[intros _;rewrite <- E;apply NoDup_nodup|trivial].
  - split;[discriminate|intro H;exfalso;apply N;now apply nodup_fixed_point].
Qed.
Theorem module_exact fs : checkModule fs = true <-> validModule fs.
Proof.
  unfold checkModule,validModule,checkBody,start.
  rewrite !andb_true_iff,unique_exact,forallb_forall.
  setoid_rewrite body_exact.
  rewrite and_assoc. apply and_iff_compat_l,and_iff_compat_l.
  destruct (callee fs 0) as [g|];[|split;[discriminate|intros [f [E _]];discriminate]].
  split.
  - destruct (params g) eqn:P,(resultTy g) eqn:R;try discriminate;intros;exists g;intuition congruence.
  - intros [f [E [P R]]]. inversion E;subst. now rewrite P,R.
Qed.
Theorem unique_type fs f live e a b :
  hasType fs f live e a -> hasType fs f live e b -> a=b.
Proof. rewrite <- !(proj1 (terms_exact fs f live)). congruence. Qed.
