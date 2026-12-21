(* Whole modules, including non-tail recursion, plus observable traces. *)
From Coq Require Import List Arith Bool ZArith.
Require Import Kakoi Domains Effects Paths Surface FamilyCheck Runtime Actions Calls Language.
Import ListNotations.
Open Scope nat_scope.

Definition blankWorld := World (fun _ => 0) 0 0 (fun _ => 0) [].
Definition integers := Decls (fun _ => ints) (fun _ => true).
Definition number n := Literal (Int n).
Definition add x y := Combine (NumOp Add) x y.
Definition dec x := Combine (NumOp Sub) x (number 1).
Definition recurse x y := CallNamed 5 (More x (More y NoArgs)).
Definition helper := Function 5 [ints;ints] ints integers
  (Branch (Combine (Compare AtMost) (ReadVar 0) (number 0))
    (Result (number 0))
    (Result (add (ReadVar 1) (recurse (dec (ReadVar 0)) (ReadVar 1))))).
Definition entryPoint := Function 1 [] ints integers (Result (recurse (number 3) (number 7))).
Definition multiply := [entryPoint;helper].
Definition parameters2 := entry [ints;ints].
Lemma first_arg : holdsAt parameters2 0 ints.
Proof. apply argument_bound. reflexivity. Qed.
Lemma second_arg : holdsAt parameters2 1 ints.
Proof. apply argument_bound. reflexivity. Qed.
Lemma literal_int M K z : typed M K (number z) ints K.
Proof. apply Value. exists z. reflexivity. Qed.
Lemma call_multiply K a b :
  typed multiply K a ints K -> typed multiply K b ints K ->
  typed multiply K (recurse a b) ints K.
Proof.
  intros A B. eapply Named with (i:=1) (f:=helper); [reflexivity|reflexivity|].
  cbn [helper inputs]. econstructor; [exact A|]. econstructor; [exact B|constructor].
Qed.
Theorem recursive_module_checked : wellFormed multiply.
Proof.
  split.
  - cbn [names multiply map name entryPoint helper].
    repeat constructor; cbn; intuition discriminate.
  - intros f [<-|[<-|[]]].
    + split; [intros [|i] A E; discriminate|].
      apply Exit with (J:=entry []). apply call_multiply; apply literal_int.
    + split.
      { intros [|[|[|i]]] A E; inversion E; subst; auto. }
      eapply Split with (J:=parameters2).
      * eapply Infix; [apply Lookup; apply first_arg|apply literal_int|apply IntCmp].
      * eapply Exit. apply literal_int.
      * eapply Exit. eapply Infix.
        -- apply Lookup; apply second_arg.
        -- apply call_multiply.
           ++ eapply Infix; [apply Lookup; apply first_arg|apply literal_int|apply IntArith].
           ++ apply Lookup; apply second_arg.
        -- apply IntArith.
Qed.
Corollary recursive_machine_safe n w : pc (execute multiply 1 w n) <> Stuck.
Proof.
  exact (proj1 (@source_safety multiply 1 w n entryPoint
    recursive_module_checked eq_refl eq_refl)).
Qed.
Definition answer a :=
  match pc a with Finished p => Some (content p) | _ => None end.
Example recursive_result : answer (execute multiply 1 blankWorld 80) = Some (Int 21).
Proof. reflexivity. Qed.

Definition ticket := Req [] 10 ReadLimit 1.
Definition restricted v := Decorated [ticket] (number v).
Definition savedArg := Function 6 [ints] ints integers (Result (TransferVar 0)).
Definition once := Function 2 [] ints integers
  (Sequence (Put 0 (CallNamed 6 (More (restricted 7) NoArgs)))
    (Sequence (Print (More (ReadVar 0) NoArgs)) (Result (ReadVar 0)))).
Definition trial := [once;savedArg].
Definition stopState a := (pc a,balances (shared a) 0,transcript (shared a)).
(* A runtime denial test. This trace is not an assertion that a source
   checker may ignore a statically known second read. *)
Example completed_line_and_debit_retained :
  stopState (execute trial 2 blankWorld 50) = (Failed PermissionDenied,0,[[Int 7]]).
Proof. reflexivity. Qed.

Definition rootWrite := Req [] 8 WriteLimit 1.
Definition initialCell := Item (Int 9) [Entry [] free []] [].
Example first_write_only :
  let '(p,w) := activateAll blankWorld initialCell [rootWrite] in
  match writeCell w (Occupied p) initialCell with
  | ok (q,t) => let '(v,u) := activateAll t q [rootWrite] in
    (frontier u,balances u 0,writeCell u (Occupied v) initialCell)
  | _ => (0,0,stuck) end = (1,0,fail PermissionDenied).
Proof. reflexivity. Qed.

Definition dieRows := [Row 1 0 0 Stop (Jump 2);Row 2 1 1 (Jump 1) Stop].
Definition memberLimits i := if Nat.eqb i 2 then [ticket] else [].
Definition bit := tagged (router dieRows (fun _ => true)).
Definition bitStart := EnterFamily dieRows (fun _ => true) memberLimits (number 0).
Definition bitUp x := FamilyUpdate dieRows (fun _ => true) memberLimits false x (number 1).
Definition bitDown x := FamilyUpdate dieRows (fun _ => true) memberLimits true x (number 1).
Definition trip := Function 0 [] bit integers (Result (bitUp (bitDown (bitUp bitStart)))).
(* Leaving variant 2 observes its temporary. Re-entry cannot refund that use. *)
Example first_activation_only :
  let a := execute [trip] 0 blankWorld 40 in
  (answer a,frontier (shared a),balances (shared a) 0) = (Some (FamilyData 2 1),1,0).
Proof. reflexivity. Qed.
Theorem checked_trip : wellFormed [trip].
Proof.
  split; [repeat constructor; cbn; tauto|].
  intros f [<-|[]]. split; [intros [|i] A E; discriminate|]. eapply Exit.
  repeat (eapply Update with (rs:=dieRows) (test:=fun _ => true);
          [reflexivity| |apply literal_int]).
  apply Inject; [reflexivity|apply literal_int].
Qed.

Require Import Elaboration SyntaxExamples.
Definition tickExample := SyntaxExamples.clock (SyntaxExamples.limited 3) SyntaxExamples.tick.
Example same_clock :
  match translate tickExample with
  | None => False
  | Some defs =>
    let a := execute defs 0 blankWorld 20 in
    answer a = option_map Int (Surface.finalValue tickExample) /\
    balances (shared a) 0 = 2 /\ frontier (shared a) = 1 end.
Proof. repeat split; reflexivity. Qed.
Example cannot_print_unreadable_temporary :
  let defs := [Function 0 [] ints integers
    (Sequence (Print (More (Decorated [Req [] 0 ReadLimit 0] (number 1)) NoArgs))
              (Result (number 1)))] in
  let a := execute defs 0 blankWorld 20 in
  pc a = Failed PermissionDenied /\ transcript (shared a) = [].
Proof. split; reflexivity. Qed.
(* A prepared index must pay before the bounds check. The receiver is
   still available during that expression, but it cannot be transferred. *)
Definition arraySlots := Decls (fun _ => vector ints) (fun _ => false).
Definition indexTrial n z := Function 0 [] ints arraySlots
  (Sequence (Put 0 (Literal (Array [Int 9])))
     (Result (Selected 0 (Decorated [Req [] 4 ReadLimit n] (number z))))).
Theorem index_typing n z : wellFormed [indexTrial n z].
Proof.
  split; [repeat constructor; cbn; tauto|].
  intros f [<-|[]]. split; [intros [|i] A E;discriminate|].
  eapply Chain with (J:=put (entry []) 0 (vector ints)).
  - eapply Assign.
    + apply Value. exists [Int 9]. split;[reflexivity|].
      constructor;[exists 9%Z;reflexivity|constructor].
    + intros m [vs [V ->]]. inversion V;subst. split;[discriminate|left;reflexivity].
    + cbn;tauto.
  - eapply Exit. eapply Select with (A:=vector ints).
    + apply just_bound.
    + cbn;tauto.
    + apply Activate,literal_int.
    + apply just_bound.
    + apply ReadItem.
Qed.
Example index_read_precedes_bounds :
  pc (execute [indexTrial 0 1] 0 blankWorld 20) = Failed PermissionDenied.
Proof. reflexivity. Qed.
Example out_of_bounds_retains_read :
  stopState (execute [indexTrial 1 1] 0 blankWorld 20) = (Failed BadIndex,0,[]).
Proof. reflexivity. Qed.
Example index_read_no_replay :
  let a := execute [indexTrial 1 0] 0 blankWorld 20 in
  (answer a,balances (shared a) 0) = (Some (Int 9),0).
Proof. reflexivity. Qed.
Example unreadable_left_stops_right :
  let calc := Function 0 [] ints integers
    (Result (add (Decorated [Req [] 5 ReadLimit 0] (number 1)) (restricted 2))) in
  let a := execute [calc] 0 blankWorld 20 in
  (pc a,frontier (shared a)) = (Failed PermissionDenied,1).
Proof. reflexivity. Qed.
