(* Lower the interval parser's concrete programs into the common source
   language. The instrumented exit exposes the final cell for comparison. *)
From Coq Require Import List ZArith Arith Lia Bool.
Require Import Kakoi Domains Effects Paths Surface Runtime Actions Calls Language Refinements.
Import ListNotations.
Set Implicit Arguments.

Definition destination p := integerRange (Source.low (decl p)) (Source.high (decl p)).
Definition cellType p := refine (destination p) ints.
Definition localTable p := Decls (fun _ => cellType p) (fun _ => true).
Definition repair p v := match v with
  | Int z => option_map Int (Source.adjust (decl p) z)
  | _ => None end.
Definition finalizeAt p e := Apply (Finalize (destination p) (Some (repair p))) e.
Definition activateQuota p := match quota p with
  | None => []
  | Some n => [Req [] (addr p) WriteLimit n] end.
Definition literal z := Literal (Int z).
Definition editExpression p e :=
  match e with
  | SetTo n => literal (Z.of_nat n)
  | Increase n => Combine (NumOp Add) (ReadVar (addr p)) (literal (Z.of_nat n))
  | Decrease n => Combine (NumOp Sub) (ReadVar (addr p)) (literal (Z.of_nat n)) end.
Fixpoint updates p es :=
  match es with
  | [] => Result (TransferVar (addr p))
  | e::rest => Sequence (Put (addr p) (finalizeAt p (editExpression p e))) (updates p rest)
  end.
Definition instrument p :=
  Function 0 [] (cellType p) (localTable p)
    (Sequence (PutWith (addr p) (activateQuota p) (finalizeAt p (literal (Surface.initial p))))
              (updates p (edits p))).
Definition translate ts := option_map (fun p => [instrument p]) (compileTokens ts).

Lemma repair_preserves p x y :
  ints x -> repair p x = Some y -> ints y.
Proof.
  intros [z ->]. unfold repair. destruct (Source.adjust _ _); inversion 1.
  eexists; reflexivity.
Qed.
Lemma finalizer_typed p M K e :
  typed M K e ints K -> typed M K (finalizeAt p e) (cellType p) K.
Proof.
  intro H. eapply Prefix; [exact H|]. apply Correction.
  intros x y V _ R. eapply repair_preserves; eauto.
Qed.
Lemma finalizer_agrees p z v :
  Source.adjust (decl p) z = Some v ->
  Intervals.within (Source.low (decl p)) (Source.high (decl p)) v ->
  unaryEval (Finalize (destination p) (Some (repair p))) (Int z) = ok (Int v).
Proof.
  intros E V. unfold unaryEval,finalize. unfold destination,integerRange.
  destruct ((Source.low (decl p) <=? z)%Z && (z <=? Source.high (decl p))%Z) eqn:C.
  - unfold Source.adjust in E. rewrite C in E. inversion E. reflexivity.
  - unfold repair. rewrite E. cbn [option_map].
    rewrite (proj2 (Z.leb_le _ _) (proj1 V)),(proj2 (Z.leb_le _ _) (proj2 V)). reflexivity.
Qed.

Lemma read_integer M p K : holdsAt K (addr p) (cellType p) ->
  typed M K (ReadVar (addr p)) ints K.
Proof.
  intro H. eapply Relax; [apply Lookup; exact H|intros v [V _]; exact V|auto].
Qed.
Lemma edit_typed M p K e : holdsAt K (addr p) (cellType p) ->
  typed M K (editExpression p e) ints K.
Proof.
  intro H. destruct e; cbn [editExpression].
  - apply Value. eexists; reflexivity.
  - eapply Infix with (A:=ints) (B:=ints); [eapply read_integer; eauto|apply Value; eexists; reflexivity|apply IntArith].
  - eapply Infix with (A:=ints) (B:=ints); [eapply read_integer; eauto|apply Value; eexists; reflexivity|apply IntArith].
Qed.
Lemma edits_typed M p es K : holdsAt K (addr p) (cellType p) ->
  flow M (localTable p) (cellType p) K (updates p es) None.
Proof.
  revert K. induction es; intros K H; cbn [updates].
  - eapply Exit. apply Move. assumption.
  - eapply Chain.
    + unfold Put. eapply Assign. apply finalizer_typed,edit_typed. exact H.
      intros m W. destruct (H m W) as [v [V _]]. split; [congruence|right;reflexivity].
      destruct a; cbn; tauto.
    + apply IHes. apply just_bound.
Qed.
Lemma instrument_checked p : wellFormed [instrument p].
Proof.
  split; [repeat constructor; cbn; tauto|].
  intros f [<-|[]]. split; [intros [|i] A E; discriminate|].
  eapply Chain.
  - eapply Assign.
    + apply finalizer_typed,Value. eexists; reflexivity.
    + intros m [vs [V ->]]. inversion V; subst.
      split; [unfold bindArgs; destruct (addr p); discriminate|right;reflexivity].
    + cbn; tauto.
  - apply edits_typed,just_bound.
Qed.
Theorem checked_tokens_link ts M : translate ts = Some M -> wellFormed M.
Proof.
  unfold translate. destruct (compileTokens ts); inversion 1; apply instrument_checked.
Qed.
Theorem tokens_to_calls ts p w n :
  compileTokens ts = Some p ->
  let a := execute [instrument p] 0 w n in
  pc a <> Stuck /\
  (forall v, pc a = Finished v ->
    exists z, content v = Int z /\
      Intervals.within (Source.low (decl p)) (Source.high (decl p)) z) /\
  extends w (shared a).
Proof.
  intro C. pose proof (checked_tokens_link ts (M:=[instrument p])
    ltac:(unfold translate; now rewrite C)) as W.
  destruct (@source_safety [instrument p] 0 w n (instrument p) W eq_refl eq_refl)
    as [S [V X]]. split; [exact S|]. split; [|exact X].
  intros v E. specialize (V v E).
  destruct V as [[z F] H]. exists z. split; [exact F|]. rewrite F in H.
  unfold destination,integerRange in H. inversion H as [B].
  rewrite andb_true_iff,!Z.leb_le in B. exact B.
Qed.
