(* Positive and negative witnesses for the executable semantics. *)
From Coq Require Import List ZArith QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Programs Frontend Probability.
Import ListNotations.
Open Scope nat_scope.
Definition oneUse := Limits [0] [] None.
Definition initialTicket :=
  State (update (fun _ => None) 0 (Some (Box (Int 7) oneUse)))
        (fun _ => 1) 0 (fun _ => 0).
Definition incr : bodies :=
  fun _ => Both (NumOp Add) (Leaf (Local 0)) (Leaf (Literal (Int 1))).
Definition proto : table := fun _ => Proto ints ints.
Example increment_linked : wellLinked immutable proto incr.
Proof.
  intro f. exists (parameter ints). unfold incr.
  eapply TBoth with (A:=ints) (B:=ints) (J:=parameter ints).
  - apply TLeaf, Lookup. reflexivity.
  - apply TLeaf, Constant. exists 1%Z. reflexivity.
  - apply IntArith.
Qed.
Definition invokeOnce := One (Invoke 0) (Leaf (Local 0)).
Example increment_typed :
  typed immutable proto Transfer (parameter ints) invokeOnce ints (forget (parameter ints) 0).
Proof.
  eapply TOp with (A:=ints) (J:=forget (parameter ints) 0).
  - apply TLeaf, Lookup. reflexivity.
  - exact (Invocation immutable proto _ 0).
Qed.
Example call_spends_once :
  match target incr 1 invokeOnce initialTicket with
  | Some (ok (v,s)) => (raw v, budget s 0, slots s 0, owed v)
  | _ => (Unit,1,None,[]) end = (Int 8,0,None,[]).
Proof. reflexivity. Qed.
Example independent_occurrences :
  target incr 0 (Both (NumOp Add) (Leaf (Local 0)) (Leaf (Local 0))) initialTicket =
    Some (fail PermissionDenied).
Proof. reflexivity. Qed.
Example underflow_reachable_without_compiler :
  execute (sourceCalls incr 0) (Drop Done) [] initialTicket = Some stuck.
Proof. reflexivity. Qed.
Example mixed_categories_stuck : pairEval (NumOp Add) (Int 1) (Truth true) = stuck.
Proof. reflexivity. Qed.
Example missing_read :
  target incr 0 (One (Op Minus) (Leaf (Draw [Int 3] oneUse)))
    (start (fun _ => 0) 0 (fun _ => 0)) = Some (fail PermissionDenied).
Proof. reflexivity. Qed.
Example time_rechecked :
  target incr 0 (Both (NumOp Add) (Leaf (Draw [Int 1] (Limits [] [] (Some 1))))
    (Seq (Leaf (Delay 1)) (Leaf (Literal (Int 4))))) initialTicket =
    Some (fail DeadlineReached).
Proof. reflexivity. Qed.

Definition leftRight :=
  [Entry [0] oneUse [0]; Entry [1] (Limits [1] [2] (Some 2)) [1]].
Definition twoFields := RecordData [(0,Int 7); (1,Int 8)].
Example sibling_uncharged :
  match target incr 0 (Leaf (Inspect leftRight [Key 0] twoFields)) initialTicket with
  | Some (ok (p,t)) => (raw p, budget t 0, budget t 1, expiry (rights p))
  | _ => (Unit,0,0,None) end = (Int 7,0,1,Some 2).
Proof. reflexivity. Qed.
Example removed_path_blocks_commit :
  commit 0 (fun _ => 0) leftRight [] = (false,(fun _ => 0),leftRight).
Proof. reflexivity. Qed.
Example removed_path_timer : deadline (replacement leftRight []) = Some 2.
Proof. reflexivity. Qed.
Definition switch := Families.Family
  (fun i z => Z.eqb (Z.of_nat i) z) (fun _ => true)
  (fun i _ => Families.Forward (S i)).
Example only_final_member :
  match target incr 0 (One (Evolve switch 0 2 (fun i => Limits [i] [] None))
    (Leaf (Literal (Int 1)))) initialTicket with
  | Some (ok (p,_)) => (raw p,reads (rights p))
  | _ => (Unit,[]) end = (FamilyData 1 1,[1]).
Proof. reflexivity. Qed.

Definition countdown :=
  [Fn 10 1 Whole Whole (IfThen (Comparison AtMost (Ref 1) (Number 0))
      (Number 0) (CallNamed 10 (Arithmetic Sub (Ref 1) (Number 1))))].
Definition entryPoint := CallNamed 10 (Number 3).
Example checked_recursion : accept countdown entryPoint = Some Whole.
Proof. reflexivity. Qed.
Example depth_cutoff : runChecked countdown entryPoint 3 (fun _ => 0) 0 (fun _ => 0) = None.
Proof. reflexivity. Qed.
Example recursive_execution :
  match runChecked countdown entryPoint 4 (fun _ => 0) 0 (fun _ => 0) with
  | Some (ok (v,_)) => raw v | _ => Unit end = Int 0.
Proof. reflexivity. Qed.
Example reject_shadow :
  accept [Fn 3 3 Whole Whole (CallNamed 3 (Number 0))] (Number 1) = None.
Proof. reflexivity. Qed.
Example reject_duplicate : accept (countdown ++ countdown) entryPoint = None.
Proof. reflexivity. Qed.
Example reject_skipped_type_error :
  accept [] (IfThen (Boolean true) (Number 0)
                    (Arithmetic Add (Boolean false) (Number 1))) = None.
Proof. reflexivity. Qed.
Example reject_invalid_world :
  accept [] (Exact (Chance.Fork 99 1 (Chance.Leaf true) Chance.Invalid)) = None.
Proof. reflexivity. Qed.
Example weighted_nested :
  Chance.odds (Chance.Fork 2 1 (Chance.Fork 1 3 (Chance.Leaf true)
     (Chance.Leaf false)) (Chance.Leaf true)) = Some (Q2Qc (1 # 2)).
Proof. unfold Chance.odds. cbn [Chance.count Chance.mix]. f_equal. apply Qc_is_canon. reflexivity. Qed.
Example zero_over_zero :
  fop Div (S754_zero false) (S754_zero true) = ok (Float S754_nan).
Proof. reflexivity. Qed.
Example ratio_reduced :
  qop Div (Q2Qc (6 # 5)) (Q2Qc (9 # 10)) = ok (Ratio (Q2Qc (4 # 3))).
Proof. change (ok (Ratio (Qcdiv (Q2Qc (6 # 5)) (Q2Qc (9 # 10)))) = ok (Ratio (Q2Qc (4 # 3)))).
  f_equal. f_equal. apply Qc_is_canon. reflexivity. Qed.
Example regex_nullable_star :
  Pattern.matches (Pattern.Star (Pattern.Alt Pattern.Eps (Pattern.Class (Nat.eqb 233))))
    [233;233] = true.
Proof. reflexivity. Qed.
Example reject_prefix_only :
  Pattern.matches (Pattern.Class (Nat.eqb 233)) [233;65] = false.
Proof. reflexivity. Qed.
Example set_skips_failure :
  Sets.union (fun _ => Some true) (fun _ => None) 1 = Some true.
Proof. reflexivity. Qed.

Require Import Statements.
Example reject_skipped_failure :
  accept [] (IfThen (Boolean true) (Number 0)
                    (Arithmetic Div (Number 1) (Number 0))) = None.
Proof. reflexivity. Qed.
Definition doneBlock := Return (Leaf (Literal Unit)).
Definition expiredPrint := PrintLine
  [Leaf (Draw [Int 3] (Limits [] [] (Some 1)));
   Seq (Leaf (Delay 1)) (Leaf (Literal (Int 4)))] doneBlock.
Example all_or_nothing_output :
  interpret (sourceCalls incr 0) expiredPrint initialTicket =
    ([],Some (fail DeadlineReached)).
Proof. reflexivity. Qed.
Example earlier_line_survives :
  interpret (sourceCalls incr 0)
    (PrintLine [Leaf (Literal (Int 1))] expiredPrint) initialTicket =
    ([[Int 1]],Some (fail DeadlineReached)).
Proof. reflexivity. Qed.
Definition addArgs := Enter [Leaf (Literal (Int 5)); Leaf (Literal (Int 6))]
  (Return (Both (NumOp Add) (Leaf (Local 0)) (Leaf (Local 1)))).
Example multi_argument_typed : block immutable proto empty addArgs ints.
Proof.
  eapply TailCall with (As:=[ints;ints]) (J:=empty).
  - eapply MoreArgs with (J:=empty).
    + apply TLeaf, Constant. exists 5%Z. reflexivity.
    + eapply MoreArgs with (J:=empty); [|constructor].
      apply TLeaf, Constant. exists 6%Z. reflexivity.
  - eapply Returns with (J:=formals 0 [ints;ints]).
    eapply TBoth with (A:=ints) (B:=ints) (J:=formals 0 [ints;ints]).
    + apply TLeaf, Lookup. reflexivity.
    + apply TLeaf, Lookup. reflexivity.
    + apply IntArith.
Qed.
Example multi_argument_result :
  match snd (interpret (sourceCalls incr 0) addArgs initialTicket) with
  | Some (ok (v,s)) => (raw v,slots s 0)
  | _ => (Unit,None) end = (Int 11,slots initialTicket 0).
Proof. reflexivity. Qed.

Require Import Selection.
Definition sharedRead := [Position (Leaf (Draw [Int 0] oneUse))].
Definition selectedRow := [Entry [0] oneUse [0]].
Example index_and_path_charge_separately :
  walk (sourceCalls incr 0) selectedRow sharedRead initialTicket (Array [Int 5]) [] None =
    Some (fail PermissionDenied).
Proof. reflexivity. Qed.
Example index_and_path_charge_twice :
  match walk (sourceCalls incr 0) selectedRow sharedRead (paid initialTicket (fun _ => 2))
             (Array [Int 5]) [] None with
  | Some (ok (p,t)) => (raw p, budget t 0,owed p)
  | _ => (Unit,0,[]) end = (Int 5,0,[]).
Proof. reflexivity. Qed.
Example earlier_index_expires :
  walk (sourceCalls incr 0) []
       [Position (Leaf (Draw [Int 0] (Limits [] [] (Some 1))));
        Position (Seq (Leaf (Delay 1)) (Leaf (Literal (Int 10))))]
       initialTicket (Array [Array [Int 9]]) [] None = Some (fail DeadlineReached).
Proof. reflexivity. Qed.
Example shared_index_typed :
  chainType immutable proto empty (vector ints) sharedRead empty ints.
Proof.
  eapply IndexStep with (H:=empty) (T:=ints).
  - apply TLeaf, Random. discriminate. constructor; [exists 0%Z; reflexivity|constructor].
  - apply ReadItem.
  - constructor.
Qed.
