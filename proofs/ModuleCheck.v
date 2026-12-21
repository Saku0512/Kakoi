(* A decidable checker for resolved functions. The evaluator operates on
   untyped Language terms. All annotations are erased before execution. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Inductive ty := Integer | Boolean | Nothing | Text | Finite (zs : list Z).
Definition sameTy (a b : ty) : {a=b}+{a<>b}.
Proof. decide equality. apply list_eq_dec,Z.eq_dec. Defined.
Definition containsZ zs v :=
  match v with Int z => existsb (Z.eqb z) zs | _ => false end.
Definition memberOf zs : Sets.pred datum := fun v => Some (containsZ zs v).
Definition meaning t : sort :=
  match t with Integer => ints | Boolean => bools | Nothing => void | Text => strings
  | Finite zs => refine (memberOf zs) ints end.
Definition acceptsDatum t v :=
  match t,v with
  | Integer,Int _ | Boolean,Truth _ | Nothing,Unit => true
  | Text,Str _ => validLiteral v
  | Finite zs,Int _ => containsZ zs v
  | _,_ => false end.
Lemma datum_ok t v : acceptsDatum t v = true -> meaning t v.
Proof.
  destruct t,v; try discriminate;intro H; try (eexists;reflexivity);try reflexivity.
  - exact (literal_sound (Str s) H).
  - split; [eexists;reflexivity|unfold memberOf;now rewrite <- H].
Qed.
Inductive bin := Math (op : arith) | Rel (op : comparisonOp) | Both | Either.
Inductive term :=
| Lit (t : ty) (v : datum) | Get (x : nat)
| Forget (a : term)
| Negate (a : term) | Invert (a : term)
| Bin (op : bin) (a b : term)
| Belongs (zs : list Z) (a : term)
| Correct (zs : list Z) (act : Z -> Z) (a : term)
| Pick (zs : list Z)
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
  | Lit _ v => Literal v | Get i => ReadVar i
  | Forget a => erase a | Negate a => Apply Minus (erase a)
  | Invert a => Apply Not (erase a)
  | Bin op a b => binary op (erase a) (erase b)
  | Belongs zs a => Apply (Member (memberOf zs)) (erase a)
  | Correct zs f a => Apply (Finalize (memberOf zs) (Some (repairWith f))) (erase a)
  | Pick zs => Draw (map Int zs)
  | Invoke i args => CallNamed i (eraseArgs args) end
with eraseArgs args :=
  match args with Nil => NoArgs | Arg e es => More (erase e) (eraseArgs es) end.
Scheme term_ind' := Induction for term Sort Prop
with actuals_ind' := Induction for actuals Sort Prop.
Combined Scheme terms_ind from term_ind', actuals_ind'.
Inductive body :=
| ExitWith (e : term)
| StoreIn (i : nat) (e : term) (k : body)
| OutputLine (args : actuals) (k : body)
| Discard (e : term) (k : body)
| Cond (g : term) (yes no : body).
Fixpoint eraseBody b :=
  match b with
  | ExitWith e => Result (erase e)
  | StoreIn i e k => Sequence (Put i (erase e)) (eraseBody k)
  | OutputLine es k => Sequence (Print (eraseArgs es)) (eraseBody k)
  | Discard e k => Sequence (Eval (erase e)) (eraseBody k)
  | Cond g y n => Branch (erase g) (eraseBody y) (eraseBody n) end.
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
  | Get i => if seen live i then Some (fst (atSlot f i)) else None
  | Forget a => match infer fs f live a with
    | Some Integer | Some (Finite _) => Some Integer | _ => None end
  | Negate a => expect (infer fs f live a) Integer Integer
  | Invert a => expect (infer fs f live a) Boolean Boolean
  | Bin op a b => match infer fs f live a,infer fs f live b with
    | Some t,Some u => binTy op t u | _,_ => None end
  | Belongs _ a => expect (infer fs f live a) Integer Boolean
  | Correct zs _ a => expect (infer fs f live a) Integer (Finite zs)
  | Pick zs => match zs with [] => None | _ => Some (Finite zs) end
  | Invoke i es =>
    match callee fs i,inferArgs fs f live es with
    | Some g,Some ts => if list_eq_dec sameTy ts (params g) then Some (resultTy g) else None
    | _,_ => None end end
with inferArgs fs f live es : option (list ty) :=
  match es with
  | Nil => Some []
  | Arg e rest => match infer fs f live e,inferArgs fs f live rest with
    | Some t,Some ts => Some (t::ts) | _,_ => None end end.


Definition validFrame f live : context := fun m => forall i,
  if seen live i then exists p, m i = Occupied p /\ fits (declared (decls f) i) p
  else m i = Vacant.
Lemma use_var f live i : seen live i = true ->
  holdsAt (validFrame f live) i (declared (decls f) i).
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
Lemma names_map fs : names (map lower fs) = map ident fs.
Proof. unfold names. rewrite map_map. reflexivity. Qed.
Lemma all_tickets zs : Forall (meaning (Finite zs)) (map Int zs).
Proof.
  apply Forall_forall. intros x X. apply in_map_iff in X as [z [<- H]].
  split;[eexists;reflexivity|]. unfold memberOf,containsZ. f_equal.
  apply existsb_exists. exists z. split;auto. apply Z.eqb_refl.
Qed.
Theorem infer_sound fs f live :
  (forall e t, infer fs f live e = Some t ->
    typed (map lower fs) (validFrame f live) (erase e) (meaning t) (validFrame f live)) /\
  (forall es ts, inferArgs fs f live es = Some ts ->
    typedArgs (map lower fs) (validFrame f live) (eraseArgs es) (map meaning ts) (validFrame f live)).
Proof.
  apply terms_ind; cbn [infer inferArgs erase eraseArgs]; intros.
  - destruct (acceptsDatum _ _) eqn:E;inversion H;subst. apply Value,datum_ok;exact E.
  - destruct (seen live x) eqn:E;inversion H;subst. apply Lookup,use_var;assumption.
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
  - destruct zs;inversion H;subst. apply Sampled;[discriminate|apply all_tickets].
  - unfold callee in H0. destruct (locate _ _) as [i|] eqn:E;[|discriminate].
    destruct (nth_error _ _) as [g|] eqn:F;[|discriminate].
    destruct (inferArgs _ _ _ _) as [us|] eqn:G;[|discriminate].
    destruct (list_eq_dec _ _ _) as [->|];inversion H0;subst.
    eapply Named with (i:=i) (f:=lower g).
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
  - now rewrite H,H0.
Qed.

Definition isType a t := match a with Some u => if sameTy u t then true else false | _ => false end.
Lemma is_type a t : isType a t = true -> a = Some t.
Proof. destruct a;cbn;[destruct sameTy|];congruence. Qed.
Fixpoint checkBody fs f live b :=
  let check := infer fs f live in
  match b with
  | ExitWith e => isType (check e) (resultTy f)
  | StoreIn i e k =>
    (negb (seen live i) || snd (atSlot f i)) &&
    isType (check e) (fst (atSlot f i)) &&
    checkBody fs f (i::live) k
  | OutputLine es k =>
    match inferArgs fs f live es with Some _ => checkBody fs f live k | _ => false end
  | Discard e k => match check e with Some _ => checkBody fs f live k | _ => false end
  | Cond g y n => isType (check g) Boolean && checkBody fs f live y && checkBody fs f live n
  end.
Lemma next_frame f live i : forall m,
  put (validFrame f live) i (declared (decls f) i) m -> validFrame f (i::live) m.
Proof.
  intros m [old [p [H [V ->]]]] j. specialize (H j). unfold seen,update. cbn [existsb].
  destruct (Nat.eq_dec j i);[subst;rewrite Nat.eqb_refl;cbn;eauto|].
  rewrite (proj2 (Nat.eqb_neq _ _) n). exact H.
Qed.
Theorem block_sound fs f b live : checkBody fs f live b = true ->
  flow (map lower fs) (decls f) (meaning (resultTy f)) (validFrame f live) (eraseBody b) None.
Proof.
  revert live. induction b; intros live E; cbn [checkBody] in E; cbn [eraseBody];
    destruct (infer_sound fs f live) as [T A].
  - apply is_type in E. eapply Exit. exact (T _ _ E).
  - rewrite !andb_true_iff in E. destruct E as [[P V] K]. apply is_type in V.
    eapply Chain;[|apply IHb;exact K]. eapply Join;[|apply next_frame].
    eapply Assign.
    + exact (T _ _ V).
    + intros m H. specialize (H i). destruct (seen live i).
      * destruct H as [p [O _]]. split;[congruence|right;exact P].
      * split;[congruence|auto].
    + rewrite (proj1 no_moves). auto.
  - destruct (inferArgs _ _ _ _) eqn:R;[|discriminate].
    eapply Chain;[eapply Output;exact (A _ _ R)|apply IHb;assumption].
  - destruct (infer _ _ _ _) eqn:R;[|discriminate].
    eapply Chain;[eapply DiscardResult;exact (T _ _ R)|apply IHb;assumption].
  - rewrite !andb_true_iff in E. destruct E as [[G Y] N]. apply is_type in G.
    eapply Split;[exact (T _ _ G)|apply IHb1;exact Y|apply IHb2;exact N].
Qed.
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
Lemma start_frame f : forall m, entry (rev (map meaning (params f))) m -> validFrame f (start f) m.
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
    now rewrite F.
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
