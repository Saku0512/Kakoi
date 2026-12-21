(* A decidable checker for resolved functions. The evaluator operates on
   untyped Language terms. All annotations are erased before execution. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Inductive ty := Integer | Boolean | Nothing | Text | Finite (zs : spans)
| Real64 | Fraction | Character | Vector (item : ty)
| Variant (id : nat) | EmptyRecord | FieldOf (id : nat) (item tail : ty)
| Unrouted | FamilyOf (rs : list row) | Named (name : string) (t : ty).
Definition sameTy (a b : ty) : {a=b}+{a<>b}.
Proof.
  decide equality; try apply string_dec;try apply Nat.eq_dec;
    first [apply list_eq_dec,rowEq|apply list_eq_dec;decide equality;apply Z.eq_dec].
Defined.
Definition containsZ zs v := match v with Int z => inclZ z zs | _ => false end.
Definition memberOf zs : Sets.pred datum := fun v => Some (containsZ zs v).
Definition cleanTag rs := router rs (fun _ => true).
Fixpoint meaning t : sort :=
  match t with Integer => ints | Boolean => bools | Nothing => void | Text => strings
  | Finite zs => refine (memberOf zs) ints
  | Real64 => floats | Fraction => ratios | Character => runes | Vector a => vector (meaning a)
  | Variant i => fun v => exists j, v = Enum i j
  | EmptyRecord => fun v => v = RecordData []
  | FieldOf i a b => fun v => exists x xs, v = RecordData ((i,x)::xs) /\
          meaning a x /\ meaning b (RecordData xs)
  | Unrouted => Actions.pending
  | FamilyOf rs => tagged (cleanTag rs)
  | Named _ u => meaning u end.
Definition acceptsDatum t v :=
  match t,v with
  | Integer,Int _ | Boolean,Truth _ | Nothing,Unit | Fraction,Ratio _ => true
  | Text,Str _ | Character,Rune _ | Real64,Float _ => validLiteral v
  | Finite zs,Int _ => containsZ zs v
  | Vector _,Array [] | EmptyRecord,RecordData [] => true
  | Variant i,Enum j _ => Nat.eqb i j
  | _,_ => false end.
Lemma datum_ok t v : acceptsDatum t v = true -> meaning t v.
Proof.
  destruct t,v;try discriminate; try (intro; eexists;reflexivity);
    try (intro;reflexivity).
  - apply (literal_sound (Str s)).
  - intro H. split; [eexists;reflexivity|unfold memberOf;now rewrite <- H].
  - apply (literal_sound (Float x)).
  - apply (literal_sound (Rune c)).
  - destruct xs;try discriminate. intro. exists [];split;constructor.
  - cbn. intro E. apply Nat.eqb_eq in E;subst;eauto.
  - destruct fields;try discriminate;reflexivity.
Qed.

(* Each additional operation has to implement its declared signature in the
   erased semantics. Proof fields are consumed by infer_sound, never by emit. *)
Record unaryRule := UOp {
  src1 : ty; dst1 : ty; build1 : expression -> expression;
  rule1 : forall M K x, typed M K x (meaning src1) K ->
                        typed M K (build1 x) (meaning dst1) K;
  unchanged1 : forall x, transfers (build1 x) = transfers x }.
Record binaryRule := BOp {
  srcL : ty; srcR : ty; dst2 : ty; build2 : expression -> expression -> expression;
  rule2 : forall M K x y, typed M K x (meaning srcL) K -> typed M K y (meaning srcR) K ->
                          typed M K (build2 x y) (meaning dst2) K;
  unchanged2 : forall x y, transfers (build2 x y) = transfers x ++ transfers y }.
Definition unaryOp a b u (P : signature1 u (meaning a) (meaning b)) : unaryRule.
Proof. refine (@UOp a b (Apply u) _ _);[intros;eapply Prefix;eauto|reflexivity]. Defined.
Definition binaryOp a b c op (P : signature2 op (meaning a) (meaning b) (meaning c)) : binaryRule.
Proof. refine (@BOp a b c (Combine op) _ _);[intros;eapply Infix;eauto|reflexivity]. Defined.
Record series := Series {
  element : ty; count : Z; atRank : Z -> datum;
  validRank : forall i, (0 <= i < count)%Z -> meaning element (atRank i) }.
Definition spanSeries (zs:spans) : series.
Proof.
  refine (@Series (Finite zs) (sizeZ zs) (fun i => Int (selectZ zs i)) _).
  intros i H. split;[eexists;reflexivity|]. unfold memberOf,containsZ. f_equal.
  exact (select_ok _ _ H).
Defined.

(* A binary split is forced only when execution reaches it. The two halves
   cover disjoint adjacent rank intervals. The odd case has a final item. *)
Fixpoint segment (n:positive) (i:Z) (run:Z -> statement) : statement :=
  match n with
  | xH => run i
  | xO m => Deferred (fun _ => Sequence (segment m i run) (segment m (i+Zpos m) run))
  | xI m => Deferred (fun _ => Sequence (segment m i run)
         (Sequence (segment m (i+Zpos m) run) (run (i+2*Zpos m)%Z)))
  end.
Definition iterateSeries d f := match count d with
  | Zpos n => segment n 0 (fun j => f (atRank d j)) | _ => Skip end.
Lemma segment_safe M D R K run n i :
  (forall j, (i <= j < i + Zpos n)%Z -> flow M D R K (run j) (Some K)) ->
  flow M D R K (segment n i run) (Some K).
Proof.
  revert i. induction n;intros i H;cbn [segment].
  - apply Defer. intro. eapply Chain with (J:=K);[|eapply Chain with (J:=K)].
    + apply IHn;intros;apply H;lia.
    + apply IHn;intros;apply H;lia.
    + apply H;lia.
  - apply Defer. intro. eapply Chain with (J:=K);apply IHn;intros;apply H;lia.
  - apply H;lia.
Qed.
Theorem series_safe M D R K d f :
  (forall v, meaning (element d) v -> flow M D R K (f v) (Some K)) ->
  flow M D R K (iterateSeries d f) (Some K).
Proof.
  intro H. unfold iterateSeries. destruct (count d) eqn:E;try apply Empty.
  apply segment_safe. intros j J. apply H,validRank. rewrite E. lia.
Qed.
Inductive bin := Math (op : arith) | Rel (op : comparisonOp) | Both | Either.
Inductive term :=
| Lit (t : ty) (v : datum) | Get (x : nat) | GetView (x:nat)
| Forget (a : term)
| Negate (a : term) | Invert (a : term)
| Bin (op : bin) (a b : term)
| Belongs (zs : spans) (a : term)
| Correct (zs : spans) (act : Z -> Z) (a : term)
| Pick (zs : spans)
| MapOne (u : unaryRule) (a : term)
| MapTwo (b : binaryRule) (x y : term)
| Witness (t : ty) (v : datum) (valid : meaning t v)
| Lottery (tickets : list datum) (t : ty) (pick : nat -> datum) (ok : forall i, meaning t (pick i))
| Invoke (id : nat) (args : actuals)
with actuals := Nil | Arg (e : term) (es : actuals).
Definition repairWith (f : Z -> Z) v :=
  match v with Int z => Some (Int (f z)) | _ => None end.
Definition binary op x y :=
  match op with
  | Math a => Combine (NumOp a) x y | Rel a => Combine (Compare a) x y
  | Both => conjunction x y | Either => disjunction x y end.
Fixpoint erase e :=
  match e with
  | Lit _ v => Literal v | Get i => ReadVar i | GetView i => ViewVar i
  | Forget a => erase a | Negate a => Apply Minus (erase a)
  | Invert a => Apply Not (erase a)
  | Bin op a b => binary op (erase a) (erase b)
  | Belongs zs a => Apply (Member (memberOf zs)) (erase a)
  | Correct zs f a => Apply (Finalize (memberOf zs) (Some (repairWith f))) (erase a)
  | Pick zs => GenerateValue (fun i => Int (sampleZ zs i))
  | MapOne u a => build1 u (erase a)
  | MapTwo b x y => build2 b (erase x) (erase y)
  | @Witness _ v _ => Literal v
  | @Lottery _ _ g _ => GenerateValue g
  | Invoke i args => CallNamed i (eraseArgs args) end
with eraseArgs args :=
  match args with Nil => NoArgs | Arg e es => More (erase e) (eraseArgs es) end.
Scheme term_ind' := Induction for term Sort Prop
with actuals_ind' := Induction for actuals Sort Prop.
Combined Scheme terms_ind from term_ind', actuals_ind'.
Record writeRule := WriteRule {
  candidateType:ty; storedType:ty; shouldDie:Sets.pred datum; whenAlive:unary;
  writeSignature:signature1 whenAlive (meaning candidateType) (meaning storedType) }.
Inductive body :=
| ExitWith (e : term)
| StoreIn (i : nat) (e : term) (k : body)
| OutputLine (render:formatter) (args : actuals) (k : body)
| Discard (e : term) (k : body)
| Cond (g : term) (yes no : body)
| Iterate (i : nat) (domain : series) (rs:list request) (inner k : body)
| Back (base:nat)
| MayEnd (i:nat) (e:term) (rule:writeRule) (k:body)
| EndLife (i:nat) (k:body)
| Relocate (x i:nat) (k:body)
| ReturnOwner (x:nat)
| PassOwner (x id i:nat) (k:body).
Fixpoint eraseBody b :=
  match b with
  | ExitWith e => Result (erase e)
  | StoreIn i e k => Sequence (Put i (erase e)) (eraseBody k)
  | OutputLine render es k => Sequence (Language.Display render (eraseArgs es)) (eraseBody k)
  | Discard e k => Sequence (Eval (erase e)) (eraseBody k)
  | Cond g y n => Branch (erase g) (eraseBody y) (eraseBody n)
  | Back n => LeaveScope n
  | MayEnd i e r k => Sequence (ResolveWrite i (erase e) (shouldDie r) (whenAlive r)) (eraseBody k)
  | EndLife i k => Sequence (Kill i) (eraseBody k)
  | ReturnOwner x => Result (TransferVar x)
  | PassOwner x id i k => Sequence (Put i (CallNamed id (More (TransferVar x) NoArgs))) (eraseBody k)
  | Relocate x i k => Sequence (Put i (TransferVar x)) (eraseBody k)
  | Iterate i d rs a k => Sequence (iterateSeries d
       (fun v => Sequence (PutWith i rs (Literal v)) (eraseBody a))) (eraseBody k) end.
Record proc := ProcDef {
  ident : nat ; params : list ty ; resultTy : ty ;
  localsOf : list (ty * bool) ; code : body
}.
Definition slotsOf f := map (fun t => (t,false)) (params f) ++ localsOf f.
Definition atSlot f i := nth i (slotsOf f) (Nothing,false).
Definition decls f := Decls (fun i => meaning (fst (atSlot f i))) (fun i => snd (atSlot f i)).
Definition lower f := Function (ident f) (map meaning (params f)) (meaning (resultTy f))
  (decls f) (Sequence Skip (eraseBody (code f))).
Definition binTy op a b :=
  match op,a,b with
  | Math _,Integer,Integer => Some Integer
  | Rel _,Integer,Integer | Rel _,Boolean,Boolean | Rel _,Text,Text
  | Both,Boolean,Boolean | Either,Boolean,Boolean => Some Boolean
  | _,_,_ => None end.
Definition expect (a : option ty) (t r : ty) :=
  match a with Some u => if sameTy u t then Some r else None | _ => None end.
Definition callee fs id :=
  match locate id (map ident fs) with Some i => nth_error fs i | _ => None end.
Fixpoint infer fs f live e : option ty :=
  match e with
  | Lit t v => if acceptsDatum t v then Some t else None
  | Get i | GetView i => if seen live i then Some (fst (atSlot f i)) else None
  | Forget a => match infer fs f live a with
    | Some Integer | Some (Finite _) => Some Integer | _ => None end
  | Negate a => expect (infer fs f live a) Integer Integer
  | Invert a => expect (infer fs f live a) Boolean Boolean
  | Bin op a b => match infer fs f live a,infer fs f live b with
    | Some t,Some u => binTy op t u | _,_ => None end
  | Belongs _ a => expect (infer fs f live a) Integer Boolean
  | Correct zs _ a => expect (infer fs f live a) Integer (Finite zs)
  | Pick zs => if (0 <? sizeZ zs)%Z then Some (Finite zs) else None
  | MapOne u a => expect (infer fs f live a) (src1 u) (dst1 u)
  | MapTwo b x y => match expect (infer fs f live x) (srcL b) (dst2 b) with Some _ => expect (infer fs f live y) (srcR b) (dst2 b) | _ => None end
  | @Witness t _ _ => Some t
  | @Lottery _ t _ _ => Some t
  | Invoke i es =>
    match callee fs i,inferArgs fs f live es with
    | Some g,Some ts => if list_eq_dec sameTy ts (params g) then Some (resultTy g) else None
    | _,_ => None end end
with inferArgs fs f live es : option (list ty) :=
  match es with
  | Nil => Some []
  | Arg e rest => match infer fs f live e,inferArgs fs f live rest with
    | Some t,Some ts => Some (t::ts) | _,_ => None end end.


Definition validFrame f live dead : context := fun m => forall i,
  if seen live i then exists p, m i = Occupied p /\ fits (declared (decls f) i) p
  else if seen dead i then True else m i = Vacant \/ (snd (atSlot f i) = true /\ m i <> Invalidated).
Lemma use_var f live dead i : seen live i = true ->
  holdsAt (validFrame f live dead) i (declared (decls f) i).
Proof. intros E m V. specialize (V i). now rewrite E in V. Qed.
Lemma expect_ok a t r u : expect a t r = Some u -> a = Some t /\ r = u.
Proof. unfold expect. destruct a;[destruct sameTy|];intuition congruence. Qed.
Lemma bin_ok M K op a b t x y :
  typed M K x (meaning a) K -> typed M K y (meaning b) K ->
  binTy op a b = Some t -> typed M K (binary op x y) (meaning t) K.
Proof.
  intros X Y E. destruct op,a,b;inversion E;subst; cbn [binary meaning] in *.
  1-4: eapply Infix; [exact X|exact Y|constructor].
  - eapply Test;[exact X|exact Y|apply Value; eexists;reflexivity].
  - eapply Test;[exact X|apply Value; eexists;reflexivity|assumption].
Qed.
Lemma names_map fs : Language.names (map lower fs) = map ident fs.
Proof. unfold Language.names. rewrite map_map. reflexivity. Qed.
Theorem infer_sound fs f live dead :
  (forall e t, infer fs f live e = Some t ->
    typed (map lower fs) (validFrame f live dead) (erase e) (meaning t) (validFrame f live dead)) /\
  (forall es ts, inferArgs fs f live es = Some ts ->
    typedArgs (map lower fs) (validFrame f live dead) (eraseArgs es) (map meaning ts) (validFrame f live dead)).
Proof.
  apply terms_ind; cbn [infer inferArgs erase eraseArgs]; intros.
  - destruct (acceptsDatum _ _) eqn:E;inversion H;subst. apply Value,datum_ok;exact E.
  - destruct (seen live x) eqn:E;inversion H;subst. apply Lookup,use_var;assumption.
  - destruct (seen live x) eqn:E;inversion H;subst. apply ViewLive,use_var;assumption.
  - destruct (infer _ _ _ _) as [u|] eqn:E;[destruct u|];inversion H0;subst.
    + apply H;reflexivity.
    + eapply Relax;[apply H;reflexivity|intros v [V _];exact V|auto].
  - apply expect_ok in H0 as [E <-]. eapply Prefix;[apply H;exact E|constructor].
  - apply expect_ok in H0 as [E <-]. eapply Prefix;[apply H;exact E|constructor].
  - destruct (infer _ _ _ a) eqn:E;[|discriminate].
    destruct (infer _ _ _ b) eqn:F;[|discriminate].
    eapply bin_ok;[apply H;reflexivity|apply H0;reflexivity|assumption].
  - apply expect_ok in H0 as [E <-]. eapply Prefix;[apply H;exact E|constructor].
  - apply expect_ok in H0 as [E <-]. eapply Prefix;[apply H;exact E|].
    apply Correction. intros x y [z ->] _ C. inversion C. eexists;reflexivity.
  - destruct (0 <? sizeZ zs)%Z eqn:E;inversion H;subst. apply GeneratedValue. intro i.
    split;[eexists;reflexivity|]. unfold memberOf,containsZ. f_equal.
    apply sample_ok,Z.ltb_lt,E.
  - apply expect_ok in H0 as [E <-]. apply rule1,H,E.
  - destruct (expect _ _ _) eqn:E;[|discriminate]. apply expect_ok in E as [F _].
    apply expect_ok in H1 as [G <-]. apply rule2;auto.
  - inversion H;subst. apply Value;assumption.
  - inversion H;subst. apply GeneratedValue;assumption.
  - unfold callee in H0. destruct (locate _ _) as [i|] eqn:E;[|discriminate].
    destruct (nth_error _ _) as [g|] eqn:F;[|discriminate].
    destruct (inferArgs _ _ _ _) as [us|] eqn:G;[|discriminate].
    destruct (list_eq_dec _ _ _) as [->|];inversion H0;subst.
    eapply Language.Named with (i:=i) (f:=lower g).
    + now rewrite names_map.
    + now rewrite nth_error_map,F.
    + apply H;reflexivity.
  - inversion H;subst. constructor.
  - destruct (infer _ _ _ _) eqn:E;[|discriminate].
    destruct (inferArgs _ _ _ _) eqn:F;inversion H1;subst.
    econstructor;[apply H;reflexivity|apply H0;reflexivity].
Qed.
Lemma no_moves :
  (forall e, transfers (erase e) = []) /\ (forall es, argumentTransfers (eraseArgs es) = []).
Proof.
  apply terms_ind;cbn;intros;try congruence.
  - destruct op;cbn; now rewrite H,H0.
  - now rewrite unchanged1.
  - now rewrite unchanged2,H,H0.
  - now rewrite H,H0.
Qed.

Definition isType a t := match a with Some u => if sameTy u t then true else false | _ => false end.
Lemma is_type a t : isType a t = true -> a = Some t.
Proof. destruct a;cbn;[destruct sameTy|];congruence. Qed.
Definition mayWrite f live dead i :=
  negb (seen dead i) && (negb (seen live i) || snd (atSlot f i)).
Definition removeSlot i live := filter (fun j => negb (Nat.eqb j i)) live.
Definition retire f x dead := if snd (atSlot f x) then dead else x::dead.
Definition returnsTo f live dead n (target:list nat * list nat) :=
  forallb (fun i => (i <? n) && seen live i) (fst target) &&
  forallb (fun i => (n <=? i) || seen (fst target) i || snd (atSlot f i)) live &&
  forallb (fun i => (n <=? i) || seen (snd target) i) dead.
Definition frameAt f (p:list nat * list nat) := validFrame f (fst p) (snd p).
Fixpoint checkFlow fs f live dead after b :=
  let check := infer fs f live in
  match b with
  | ExitWith e => isType (check e) (resultTy f)
  | StoreIn i e k =>
    mayWrite f live dead i && isType (check e) (fst (atSlot f i)) &&
    checkFlow fs f (i::live) dead after k
  | OutputLine _ es k =>
    match inferArgs fs f live es with Some _ => checkFlow fs f live dead after k | _ => false end
  | Discard e k => match check e with Some _ => checkFlow fs f live dead after k | _ => false end
  | Cond g y n => isType (check g) Boolean && checkFlow fs f live dead after y && checkFlow fs f live dead after n
  | Iterate i d rs a k =>
    mayWrite f live dead i && isType (Some (element d)) (fst (atSlot f i)) &&
    checkFlow fs f (i::live) dead (Some (live,dead)) a && checkFlow fs f live dead after k
  | Back n => match after with None => false | Some target => returnsTo f live dead n target end
  | MayEnd i e r k =>
      seen live i && snd (atSlot f i) && mayWrite f live dead i &&
      isType (check e) (candidateType r) && isType (Some (storedType r)) (fst (atSlot f i)) &&
      checkFlow fs f (removeSlot i live) (i::dead) after k
  | EndLife i k => seen live i && snd (atSlot f i) &&
      checkFlow fs f (removeSlot i live) (i::dead) after k
  | ReturnOwner x => seen live x && isType (Some (fst (atSlot f x))) (resultTy f)
  | PassOwner x id i k => match callee fs id with
    | Some g => match params g with
      | [u] => negb (Nat.eqb i x) && seen live x && mayWrite f live dead i &&
               isType (Some (fst (atSlot f x))) u && isType (Some (resultTy g)) (fst (atSlot f i)) &&
               checkFlow fs f (i::removeSlot x live) (retire f x dead) after k
      | _ => false end
    | _ => false end
  | Relocate x i k =>
      negb (Nat.eqb i x) && seen live x && mayWrite f live dead i &&
      isType (Some (fst (atSlot f x))) (fst (atSlot f i)) &&
      checkFlow fs f (i::removeSlot x live) (retire f x dead) after k
  end.
Definition checkBody fs f live := checkFlow fs f live [] None.
Lemma may_write f live dead i : mayWrite f live dead i = true -> canPut (decls f) i (validFrame f live dead).
Proof.
  unfold mayWrite. rewrite andb_true_iff,negb_true_iff. intros [D P] m H.
  specialize (H i). rewrite D in H. destruct (seen live i).
  - destruct H as [p [O _]]. split;[congruence|right;exact P].
  - destruct H as [H|[M N]];split;auto;congruence.
Qed.
Lemma seen_iff xs i : seen xs i = true <-> In i xs.
Proof.
  unfold seen. rewrite existsb_exists. split.
  - intros [j [H E]]. apply Nat.eqb_eq in E;congruence.
  - intros H. exists i. split;auto. apply Nat.eqb_refl.
Qed.
Lemma back_ok f live dead n target : returnsTo f live dead n target = true ->
  forall m, released n (validFrame f live dead) m -> frameAt f target m.
Proof.
  unfold returnsTo. rewrite !andb_true_iff,!forallb_forall. intros [[A B] C] m [old [V ->]] i.
  specialize (V i). unfold releaseFrom. destruct (seen (fst target) i) eqn:E.
  - specialize (A i (proj1 (seen_iff _ _) E)). apply andb_true_iff in A as [I L].
    now rewrite I,L in *.
  - destruct (seen (snd target) i) eqn:D;[exact Logic.I|].
    destruct (i <? n) eqn:I;[|auto]. apply Nat.ltb_lt in I.
    assert (Q : (n <=? i) = false) by (apply Nat.leb_gt;lia).
    destruct (seen live i) eqn:F.
    + specialize (B i (proj1 (seen_iff _ _) F)). rewrite Q,E in B.
      destruct V as [p [O _]]. right;split;[exact B|congruence].
    + destruct (seen dead i) eqn:G;[|exact V].
      specialize (C i (proj1 (seen_iff _ _) G)). rewrite Q,D in C. discriminate.
Qed.
Lemma next_frame f live dead i : forall m,
  put (validFrame f live dead) i (declared (decls f) i) m -> validFrame f (i::live) dead m.
Proof.
  intros m [old [p [H [V ->]]]] j. specialize (H j). unfold seen,update. cbn [existsb].
  destruct (Nat.eq_dec j i);[subst;rewrite Nat.eqb_refl;cbn;eauto|].
  rewrite (proj2 (Nat.eqb_neq _ _) n). exact H.
Qed.
Lemma seen_remove i j live :
  seen (removeSlot i live) j = (negb (Nat.eqb j i) && seen live j).
Proof.
  apply Bool.eq_true_iff_eq. rewrite andb_true_iff,!seen_iff.
  unfold removeSlot. rewrite filter_In. tauto.
Qed.
Lemma killed_frame f live dead i m :
  killed (validFrame f live dead) i m -> validFrame f (removeSlot i live) (i::dead) m.
Proof.
  intros [old [H ->]] j. specialize (H j). rewrite seen_remove.
  unfold update. change (seen (i::dead) j) with (Nat.eqb j i || seen dead j).
  destruct (Nat.eq_dec j i);[subst;rewrite Nat.eqb_refl;exact Logic.I|].
  rewrite (proj2 (Nat.eqb_neq _ _) n). exact H.
Qed.
Lemma uncertain_frame f live dead i m :
  put (validFrame f live dead) i (declared (decls f) i) m ->
  validFrame f (removeSlot i live) (i::dead) m.
Proof.
  intros [old [p [V [_ ->]]]] j. specialize (V j). rewrite seen_remove.
  unfold update. change (seen (i::dead) j) with (Nat.eqb j i || seen dead j).
  destruct (Nat.eq_dec j i);[subst;rewrite Nat.eqb_refl;exact Logic.I|].
  rewrite (proj2 (Nat.eqb_neq _ _) n). exact V.
Qed.
Lemma transferred_frame f live dead x m :
  taken (validFrame f live dead) x m -> validFrame f (removeSlot x live) (retire f x dead) m.
Proof.
  intros [old [p [H [_ ->]]]] j. specialize (H j). rewrite seen_remove.
  unfold update,retire. destruct (Nat.eq_dec j x);[subst;rewrite Nat.eqb_refl|].
  - destruct (snd (atSlot f x)) eqn:M.
    + cbn [negb andb]. destruct (seen dead x);[exact Logic.I|].
      right;split;[reflexivity|unfold vacate;destruct restrictedItem;discriminate].
    + change (seen (x::dead) x) with (Nat.eqb x x || seen dead x). rewrite Nat.eqb_refl. exact Logic.I.
  - rewrite (proj2 (Nat.eqb_neq _ _) n). destruct (snd (atSlot f x));[exact H|].
    change (seen (x::dead) j) with (Nat.eqb j x || seen dead j).
    rewrite (proj2 (Nat.eqb_neq _ _) n). exact H.
Qed.
Theorem flow_sound fs f b live dead after : checkFlow fs f live dead after b = true ->
  flow (map lower fs) (decls f) (meaning (resultTy f)) (validFrame f live dead) (eraseBody b)
    (option_map (frameAt f) after).
Proof.
  revert live dead after. induction b; intros live dead after E; cbn [checkFlow] in E; cbn [eraseBody];
    destruct (infer_sound fs f live dead) as [T A].
  - apply is_type in E. eapply Exit. exact (T _ _ E).
  - rewrite !andb_true_iff in E. destruct E as [[P V] K]. apply is_type in V.
    eapply Chain;[|apply IHb;exact K]. eapply Join;[|apply next_frame].
    eapply Assign.
    + exact (T _ _ V).
    + apply may_write;assumption.
    + rewrite (proj1 no_moves). auto.
  - destruct (inferArgs _ _ _ _) eqn:R;[|discriminate].
    eapply Chain;[eapply Output;exact (A _ _ R)|apply IHb;assumption].
  - destruct (infer _ _ _ _) eqn:R;[|discriminate].
    eapply Chain;[eapply DiscardResult;exact (T _ _ R)|apply IHb;assumption].
  - rewrite !andb_true_iff in E. destruct E as [[G Y] N]. apply is_type in G.
    eapply Split;[exact (T _ _ G)|apply IHb1;exact Y|apply IHb2;exact N].
  - rewrite !andb_true_iff in E. destruct E as [[[W D] B] K]. apply is_type in D.
    injection D as D. eapply Chain;[|apply IHb2;exact K].
    apply series_safe. intros v V.
    eapply Chain;[|exact (IHb1 (i::live) dead (Some (live,dead)) B)].
    eapply Join;[|apply next_frame]. eapply Assign.
    + apply Value. unfold decls,declared. now rewrite <- D.
    + apply may_write;assumption.
    + cbn;auto.
  - destruct after;[|discriminate]. eapply Join;[apply Leave|apply back_ok;assumption].
  - rewrite !andb_true_iff in E. destruct E as [[[[[L M] P] X] Y] C].
    apply is_type in X,Y. injection Y as Y.
    eapply Chain;[|apply IHb;exact C].
    eapply ConditionalWrite.
    + exact (T _ _ X).
    + rewrite (proj1 no_moves);auto.
    + apply use_var;assumption.
    + exact M.
    + apply may_write;assumption.
    + unfold decls,declared. rewrite <- Y. apply writeSignature.
    + apply killed_frame.
    + apply uncertain_frame.
  - rewrite !andb_true_iff in E. destruct E as [[L M] C].
    eapply Chain;[|apply IHb;exact C]. eapply Join;[|apply killed_frame].
    eapply Invalidation;[apply use_var;assumption|exact M].
  - rewrite !andb_true_iff in E. destruct E as [[[[N L] P] D] C].
    apply is_type in D. injection D as D. apply negb_true_iff,Nat.eqb_neq in N.
    eapply Chain;[|apply IHb;exact C]. eapply Join;[|apply next_frame].
    eapply Join with (J:=put (taken (validFrame f live dead) x) i (declared (decls f) i));[|intros m [old [v [H [Y ->]]]];exists old,v;split;[apply transferred_frame;exact H|auto]].
    eapply Assign.
    + unfold decls,declared. rewrite <- D. apply Move,use_var;assumption.
    + intros m [old [p [H [_ ->]]]]. unfold update.
      destruct (Nat.eq_dec i x);[congruence|]. exact (@may_write f live dead i P old H).
    + cbn. intuition congruence.
  - apply andb_true_iff in E as [L V]. apply is_type in V. injection V as V.
    rewrite <- V. eapply Exit. apply Move,use_var;assumption.
  - unfold callee in E. destruct (locate _ _) as [j|] eqn:J;[|discriminate].
    destruct (nth_error _ _) as [g|] eqn:G;[|discriminate].
    destruct (params g) as [|a [|other more]] eqn:F;try discriminate.
    rewrite !andb_true_iff in E. destruct E as [[[[[N L] P] D] U] C].
    apply is_type in D. injection D as D. apply is_type in U. injection U as U.
    apply negb_true_iff,Nat.eqb_neq in N.
    eapply Chain;[|apply IHb;exact C]. eapply Join;[|apply next_frame].
    eapply Join with (J:=put (taken (validFrame f live dead) x) i (declared (decls f) i)).
    2: { intros m [old [v [H [Y ->]]]]. exists old,v;split;[apply transferred_frame;exact H|auto]. }
    eapply Assign.
    + unfold decls,declared. rewrite <- U.
      eapply Language.Named with (i:=j) (f:=lower g).
      * now rewrite names_map.
      * now rewrite nth_error_map,G.
      * cbn [inputs lower]. rewrite F,<-D. econstructor;[apply Move,use_var;assumption|constructor].
    + intros m [old [p [H [_ ->]]]]. unfold update.
      destruct (Nat.eq_dec i x);[congruence|]. exact (@may_write f live dead i P old H).
    + cbn. intuition congruence.
Qed.
Corollary block_sound fs f b live : checkBody fs f live b = true ->
  flow (map lower fs) (decls f) (meaning (resultTy f)) (validFrame f live []) (eraseBody b) None.
Proof. exact (flow_sound fs f b live [] None). Qed.
Definition start f := seq 0 (List.length (params f)).
Lemma param_slot f i t : nth_error (params f) i = Some t -> atSlot f i = (t,false).
Proof.
  intro H. unfold atSlot,slotsOf. eapply nth_error_nth.
  rewrite nth_error_app1, nth_error_map,H;[reflexivity|].
  rewrite length_map. apply nth_error_Some. congruence.
Qed.
Lemma param_schema f :
  parameter_types (decls f) (rev (map meaning (params f))).
Proof.
  intros i A E. rewrite rev_involutive,nth_error_map in E.
  destruct (nth_error _ _) eqn:F;inversion E;subst.
  unfold decls,declared. rewrite (param_slot f _ F). auto.
Qed.
Lemma starts_live f i : seen (start f) i = true <-> i < List.length (params f).
Proof.
  unfold seen,start. rewrite existsb_exists. split.
  - intros [j [J Q]]. apply Nat.eqb_eq in Q;subst. apply in_seq in J. lia.
  - intro H. exists i. split;[apply in_seq;lia|apply Nat.eqb_refl].
Qed.
Lemma start_frame f : forall m, entry (rev (map meaning (params f))) m -> validFrame f (start f) [] m.
Proof.
  intros m E i. destruct (seen (start f) i) eqn:X.
  - apply starts_live in X. apply nth_error_Some in X.
    destruct (nth_error (params f) i) as [t|] eqn:H;[|contradiction].
    unfold decls,declared. rewrite (param_slot f _ H).
    eapply argument_bound;[rewrite rev_involutive,nth_error_map,H;reflexivity|exact E].
  - assert (N : ~ i < List.length (params f)) by (rewrite <- starts_live;congruence).
    destruct E as [vs [V ->]]. unfold bindArgs.
    assert (L : List.length (rev (map meaning (params f))) = List.length vs).
    { clear N X. generalize dependent (rev (map meaning (params f))).
      intros l T. induction T;cbn;auto. }
    rewrite length_rev,length_map in L.
    assert (F : nth_error (rev vs) i = None) by (apply nth_error_None;rewrite length_rev;lia).
    left. now rewrite F.
Qed.

Definition unique ids :=
  if list_eq_dec Nat.eq_dec (nodup Nat.eq_dec ids) ids then true else false.
Definition checkModule fs :=
  unique (map ident fs) && forallb (fun f => checkBody fs f (start f) (code f)) fs &&
  match callee fs 0 with
  | Some f => match params f, resultTy f with [],Nothing => true | _,_ => false end
  | None => false end.
Definition moduleSafe fs :=
  wellFormed (map lower fs) /\
  forall w delays, let a := timed (map lower fs) 0 w delays in
    invariant (compile (map lower fs)) void (pc a) /\ pc a <> Stuck /\
    (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Theorem module_sound fs : checkModule fs = true -> moduleSafe fs.
Proof.
  unfold checkModule. rewrite !andb_true_iff. intros [[U B] C].
  assert (W : wellFormed (map lower fs)).
  { split.
    - rewrite names_map. unfold unique in U.
      destruct list_eq_dec as [E|];[rewrite <- E;apply NoDup_nodup|discriminate].
    - intros g G. apply in_map_iff in G as [f [<- F]].
      split;[apply param_schema|]. cbn [lower implementation].
      eapply Chain;[eapply Join;[apply Empty|apply start_frame]|].
      apply block_sound. exact (proj1 (forallb_forall _ _) B _ F). }
  split;[exact W|]. intros w delays.
  unfold callee in C. destruct (locate _ _) as [i|] eqn:E;[|discriminate].
  destruct (nth_error _ _) as [f|] eqn:F;[|discriminate].
  destruct (params f) eqn:P;[|discriminate]. destruct (resultTy f) eqn:R;try discriminate.
  assert (A : nth_error (map lower fs) (address (map lower fs) 0) = Some (lower f)).
  { unfold address. rewrite names_map,E,nth_error_map,F. reflexivity. }
  assert (D : inputs (lower f) = []) by (cbn;now rewrite P).
  pose proof (@timed_safety _ 0 _ w delays W A D) as T.
  cbn [lower output] in T. rewrite R in T. exact T.
Qed.
