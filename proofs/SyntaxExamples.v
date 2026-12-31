(* Computations on v0.3.0 token streams. The negative witnesses change
   one grammar or validation rule at a time. *)
From Coq Require Import List ZArith QArith.QArith QArith.Qcanon.
Require Import Kakoi Domains Effects Programs Frontend Surface FamilyCheck Forms.
Import ListNotations.
Open Scope nat_scope.

Definition intervalTokens i a b :=
  [Ty;Id i;IsKw;IntKw;Lb;Digits a;Dots;Digits b;Rb].
Definition clock policy body :=
  intervalTokens 1 0 23 ++ policy ++
  [FnKw;Main;Lp;Rp;Lc;LetKw;MutKw;Id 2;Colon;Id 1;Assign;Digits 23;Semi] ++ body ++ [Rc].
Definition wrapping := [PolicyArrow;WrapKw;Semi].
Definition tick := [Id 2;PlusEq;Digits 1;Semi].
Example midnight : finalValue (clock wrapping tick) = Some 0%Z.
Proof. reflexivity. Qed.
Example strict_rejected : compileTokens (clock [Semi] tick) = None.
Proof. reflexivity. Qed.
Example attribute_not_action : parseProgram (clock [At;WrapKw;Semi] tick) = None.
Proof. reflexivity. Qed.
Example no_missing_type_terminator : parseProgram (clock [PolicyArrow;WrapKw] tick) = None.
Proof. reflexivity. Qed.
Example reset_valid : finalValue (clock
  [PolicyArrow;RespawnKw;Lp;Digits 12;Rp;Semi] tick) = Some 12%Z.
Proof. reflexivity. Qed.
Example reset_invalid : compileTokens (clock
  [PolicyArrow;RespawnKw;Lp;Digits 24;Rp;Semi] []) = None.
Proof. reflexivity. Qed.
Example return_requires_semi : parseProgram (clock wrapping [ReturnKw]) = None.
Proof. reflexivity. Qed.
Example no_implicit_terminator :
  parseProgram (clock wrapping [Id 2;PlusEq;Digits 1]) = None.
Proof. reflexivity. Qed.
Example no_extra_terminator : parseProgram (clock wrapping tick ++ [Semi]) = None.
Proof. reflexivity. Qed.
Example wrong_target : parseProgram (clock wrapping (emit 3 (Increase 1))) = None.
Proof. reflexivity. Qed.
Example day : finalValue (clock wrapping
  ([ForKw;Lp;Id 3;InKw;Id 1;Rp;Lc] ++ tick ++ [Rc;ReturnKw;Semi])) = Some 23%Z.
Proof. reflexivity. Qed.
Example loop_needs_parentheses : parseProgram (clock wrapping
  ([ForKw;Id 3;InKw;Id 1;Lc] ++ tick ++ [Rc])) = None.
Proof. reflexivity. Qed.

Definition choice arrow last :=
  [FnKw;Id 4;Lp;Id 5;Colon;BoolKw;Rp;arrow;IntKw;Lc;
   IfKw;Lp;Id 5;Rp;Lc;ReturnKw;Digits 1;Semi;Rc;ElseKw;
   IfKw;Lp;FalseKw;Rp;Lc;ReturnKw;Digits 2;Semi;Rc;ElseKw;
   Lc;ReturnKw;last;Semi;Rc;Rc].
Example nested_conditional :
  match checkedFunction (choice ResultArrow (Digits 3)) false with
  | Some f => match runChecked [f] (call f false) 1 (fun _ => 0) 0 (fun _ => 0) with
              | Some (ok (v,_)) => Some (raw v)
              | _ => None end
  | _ => None end = Some (Int 3).
Proof. reflexivity. Qed.
Example arrow_separation : parseFunction (choice PolicyArrow (Digits 3)) = None.
Proof. reflexivity. Qed.
Example check_both_returns : checkedFunction (choice ResultArrow TrueKw) true = None.
Proof. reflexivity. Qed.

Definition egg := intervalTokens 1 0 9 ++
  [Lc;Over;PolicyArrow;EvolveKw;Lp;Id 2;Rp;Semi;Rc;Semi].
Definition chicken := intervalTokens 2 10 99 ++
  [Lc;Under;PolicyArrow;EvolveKw;Lp;Id 1;Rp;Semi;
      Over;PolicyArrow;EvolveKw;Lp;Id 3;Rp;Semi;Rc;Semi].
Definition phoenix := intervalTokens 3 100 999 ++
  [Lc;Under;PolicyArrow;EvolveKw;Lp;Id 2;Rp;Semi;
      Over;PolicyArrow;ClampKw;Semi;Rc;Semi].
Definition group kw := [kw;Id 4;IsKw;Id 1;Bar;Id 2;Bar;Id 3;Semi].
Definition pet := egg ++ chicken ++ phoenix ++ group FamilyKw.
Definition petRows := [Row 1 0 9 Stop (Jump 2); Row 2 10 99 (Jump 1) (Jump 3);
                       Row 3 100 999 (Jump 2) Cap].
Example pet_checked : loadFamily pet = Some petRows.
Proof. reflexivity. Qed.
Example explicit_family_required :
  loadFamily (egg ++ chicken ++ phoenix ++ group Ty) = None /\
  ordinaryValue petRows (group Ty) 5 = Some (I 5).
Proof. split; reflexivity. Qed.
Example pending_injection : advance petRows (fun _ => true) 1 10 = ok (Tagged 2 10).
Proof. reflexivity. Qed.
Example backward_route : advance petRows (fun _ => true) 3 5 = ok (Tagged 1 5).
Proof. reflexivity. Qed.
Example route_before_union : advance petRows (fun _ => true) 1 1000 = ok (Tagged 3 999).
Proof. reflexivity. Qed.
Example fresh_is_strict : activate petRows (fun _ => true) 1000 = fail CorrectionFailed.
Proof. reflexivity. Qed.
Example predicate_is_final : advance petRows (fun z => (z <? 999)%Z) 1 1000 =
  fail CorrectionFailed.
Proof. reflexivity. Qed.
Example unknown_origin : advance petRows (fun _ => true) 9 5 = fail CorrectionFailed.
Proof. reflexivity. Qed.
Example cycle_stops : advance
  [Row 1 0 1 Stop (Jump 2); Row 2 3 4 (Jump 1) Stop]
  (fun _ => true) 1 2 = fail CorrectionFailed.
Proof. reflexivity. Qed.
Example cycle_preserves_destination : atomicAdvance
  [Row 1 0 1 Stop (Jump 2); Row 2 3 4 (Jump 1) Stop]
  (fun _ => true) 1 2 (Tagged 1 0) = Tagged 1 0.
Proof. reflexivity. Qed.
Example no_policy_on_family :
  parseGroup [FamilyKw;Id 4;IsKw;Id 1;Bar;Id 2;PolicyArrow;WrapKw;Semi] = None.
Proof. reflexivity. Qed.
Example no_refined_member :
  parseGroup [FamilyKw;Id 4;IsKw;Id 1;Bar;Id 2;Lb;Digits 10;Rb;Semi] = None.
Proof. reflexivity. Qed.
Example branch_needs_terminator : sides [Lc;Over;PolicyArrow;ClampKw;Rc;Semi] = None.
Proof. reflexivity. Qed.
Example outer_terminator_required : sides [Lc;Over;PolicyArrow;ClampKw;Semi;Rc] = None.
Proof. reflexivity. Qed.
Example comparison_not_direction : sides [Lc;GtSign;PolicyArrow;ClampKw;Semi;Rc;Semi] = None.
Proof. reflexivity. Qed.
Example duplicate_direction : sides
  [Lc;Over;PolicyArrow;ClampKw;Semi;Over;PolicyArrow;StrictKw;Semi;Rc;Semi] = None.
Proof. reflexivity. Qed.
Example overlapping : familyOK [Row 1 0 2 Stop (Jump 2);Row 2 2 3 Stop Stop] = false.
Proof. reflexivity. Qed.
Example disconnected : familyOK [Row 1 0 1 Stop (Jump 2);Row 2 2 3 Stop Stop;
  Row 3 4 5 Stop Stop] = false.
Proof. reflexivity. Qed.
Example reverse_only : familyOK [Row 2 2 3 Stop Stop;Row 1 0 1 Stop (Jump 2)] = true.
Proof. reflexivity. Qed.
Example bad_target : familyOK [Row 1 0 1 Stop (Jump 2);Row 2 2 3 (Jump 9) Stop] = false.
Proof. reflexivity. Qed.
Example self_edge : familyOK [Row 1 0 1 (Jump 1) (Jump 2);Row 2 2 3 Stop Stop] = false.
Proof. reflexivity. Qed.
Example same_identifier : familyOK [Row 1 0 1 Stop Stop;Row 1 2 3 Stop Stop] = false.
Proof. reflexivity. Qed.

Example counted_then_indexed :
  parseDraw [Lp;Counted 3;IntKw;Lb;Digits 7;Rb;Rp;Lb;Digits 1;Rb] =
  Some (IndexDraw (DrawAtom (Some 3) IntBase (Some 7)) 1).
Proof. reflexivity. Qed.
Example separated_count : parseDraw [Digits 3;Question;Id 1] = None.
Proof. reflexivity. Qed.
Example not_an_index : parseDraw [Question;Id 1;Lb;Id 2;Rb] = None.
Proof. reflexivity. Qed.
Definition oddsExample tail :=
  [LetKw;Id 1;Colon;Id 3;Assign;OddsKw;Lc;
   LetKw;Id 2;Colon;IntKw;Lb;Digits 1;Dots;Digits 2;Rb;Assign;
   Question;IntKw;Lb;Digits 1;Dots;Digits 2;Rb;Semi;
   Id 2;EqEq;Digits 1] ++ tail.
Example one_half :
  match oddsBinding (oddsExample [Rc;Semi]) with
  | Some (a,b,k) => Chance.odds (event a b k)
  | None => None end = Some (Q2Qc (1#2)).
Proof. reflexivity. Qed.
Example no_inner_semicolon : oddsBinding (oddsExample [Semi;Rc;Semi]) = None.
Proof. reflexivity. Qed.
Example no_missing_semicolon : oddsBinding (oddsExample [Rc]) = None.
Proof. reflexivity. Qed.

Definition limited n := [PolicyArrow;WrapKw;At;WritesKw;Lp;Digits n;Rp;Semi].
Example initialization_is_free : finalValue (clock (limited 0) []) = Some 23%Z.
Proof. reflexivity. Qed.
Example exactly_three_writes :
  finalValue (clock (limited 3) (tick ++ tick ++ tick)) = Some 2%Z.
Proof. reflexivity. Qed.
Example fourth_write_rejected :
  compileTokens (clock (limited 3) (tick ++ tick ++ tick ++ tick)) = None.
Proof. reflexivity. Qed.
Example policy_before_attributes :
  parseProgram (clock [At;WritesKw;Lp;Digits 1;Rp;PolicyArrow;WrapKw;Semi] tick) = None.
Proof. reflexivity. Qed.
Example repeated_name_rejected :
  install petRows [FamilyKw;Id 4;IsKw;Id 1;Bar;Id 1;Bar;Id 3;Semi] = None.
Proof. reflexivity. Qed.
Example single_member_rejected : parseGroup [FamilyKw;Id 4;IsKw;Id 1;Semi] = None.
Proof. reflexivity. Qed.
Example empty_domain_rejected : familyOK [Row 1 2 1 Stop (Jump 2);Row 2 3 4 Stop Stop] = false.
Proof. reflexivity. Qed.
Example wrong_guard_syntax :
  arms [IfKw;TrueKw;Lc;ReturnKw;Digits 1;Semi;Rc;ElseKw;Lc;ReturnKw;Digits 0;Semi;Rc;Rc] = None.
Proof. reflexivity. Qed.
