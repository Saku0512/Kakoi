(* Complete source programs for the Kakoi v0.3.0 decision table. *)
From Coq Require Import String List ZArith.
Require Import Kakoi Domains Scanning Modules Verdicts Checking Diagnostics ModuleTests.
Import ListNotations.
Open Scope string_scope.
Definition decision r :=
  match r with Ready _ | CheckedFragment => None
  | Refused d _ => Some (cause d) | Incomplete c _ _ _ => Some c end.
Definition source_guard := "fn cancel(x: int[0..9]) {     let difference: int = x - x;     if (difference in int[0..0]) {         let zero: int[0..0] = difference;         print(zero);     } } fn main(){cancel(3);}".
Example case_guard : decision (checkProgram source_guard) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_interval := "fn cancel(x:int[0..9]){let z:int[0..0]=x-x;}fn main(){cancel(3);}".
Example case_interval : decision (checkProgram source_interval) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_yes := "fn main(){let z:int[0..9]=?int[0..9];}".
Example case_yes : decision (checkProgram source_yes) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_no := "fn main(){let z:int[0..9]=?int[10..11];}".
Example case_no : decision (checkProgram source_no) = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Definition source_mixed := "fn main(){let z:int[0..9]=?int[0..10];}".
Example case_mixed : decision (checkProgram source_mixed) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_constant := "fn main(){let x:int=3;let z:int[0..0]=x-x;}".
Example case_constant : decision (checkProgram source_constant) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_join := "fn f(b:bool){let mut x:int=0;if(b){x=10;}let z:int[0..9]=x;}fn main(){}".
Example case_join : decision (checkProgram source_join) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_dead := "fn main(){print(false && (1/0==0));}".
Example case_dead : decision (checkProgram source_dead) = Some ZeroDivisor.
Proof. vm_compute. reflexivity. Qed.
Definition source_deaduse := "type T is int @uses(0);fn main(){let x:T=1;print(false && (x in int));}".
Example case_deaduse : decision (checkProgram source_deaduse) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_unk := "fn f(d:int){print(1/d);}fn main(){}".
Example case_unk : decision (checkProgram source_unk) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_unkwrite := "fn f(d:int){let z:int[1]=1/d;}fn main(){}".
Example case_unkwrite : decision (checkProgram source_unkwrite) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_failed := "fn main(){let x:int[1]=1/0;}".
Example case_failed : decision (checkProgram source_failed) = Some ZeroDivisor.
Proof. vm_compute. reflexivity. Qed.
Definition source_order := "fn main(){print(1/0);print(unknown);}".
Example case_order : decision (checkProgram source_order) = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Definition source_unknown := "fn main(){print(first,second);}".
Example case_unknown : decision (checkProgram source_unknown) = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Definition source_draw := "fn main(){let x:int=?int;}".
Example case_draw : decision (checkProgram source_draw) = Some InvalidDomain.
Proof. vm_compute. reflexivity. Qed.
Definition source_read := "type T is int @uses(1);fn main(){let x:T=5;print(x-x);}".
Example case_read : decision (checkProgram source_read) = Some DeniedAccess.
Proof. vm_compute. reflexivity. Qed.
Definition source_loop1 := "type T is int @uses(1);fn main(){let t:T=1;for(i in int[1]){let y:T=t;}}".
Example case_loop1 : decision (checkProgram source_loop1) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_loop2 := "type T is int @uses(1);fn main(){let t:T=1;for(i in int[1..2]){let y:T=t;}}".
Example case_loop2 : decision (checkProgram source_loop2) = Some InvalidState.
Proof. vm_compute. reflexivity. Qed.
Definition source_opaque := "type Even is int where value % 2 == 0;fn f(x:int){let y:Even=x;}fn main(){}".
Example case_opaque : decision (checkProgram source_opaque) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_fact := "type Port is int[1..65535];fn main(){let mut x:int=80;if(x in Port){x=0;let y:Port=x;}}".
Example case_fact : decision (checkProgram source_fact) = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Definition source_secret1 := "type T is int @uses(0);fn main(){let x:T=1728;print(1/(x-1729));}".
Example case_secret1 : decision (checkProgram source_secret1) = Some DeniedAccess.
Proof. vm_compute. reflexivity. Qed.
Definition source_secret2 := "type T is int @uses(0);fn main(){let x:T=1729;print(1/(x-1729));}".
Example case_secret2 : decision (checkProgram source_secret2) = Some DeniedAccess.
Proof. vm_compute. reflexivity. Qed.
Definition source_disabled := "fn main(){if(false){print(odds {true});}}".
Example case_disabled : decision (check03 Executable (Features false true true) None source_disabled) = Some UnsupportedExtension.
Proof. vm_compute. reflexivity. Qed.
Definition source_noCover := "type OnlyZero is int where value == 0;fn main(){print(OnlyZero::size);}".
Example case_noCover : decision (checkProgram source_noCover) = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Definition source_cover := "type OnlyZero is int[-1..1] where value == 0;fn main(){print(OnlyZero::size);}".
Example case_cover : decision (checkProgram source_cover) = None.
Proof. vm_compute. reflexivity. Qed.
Definition source_predicate := "type Inv is int where 1 / value > 0;fn main(){let n:Inv=0;}".
Example case_predicate : decision (checkProgram source_predicate) = Some PredicateError.
Proof. vm_compute. reflexivity. Qed.
Definition source_correction := "type Money is int[0..10000]{underflow=>0;overflow=>value/2;};fn main(){print(Money(30000));}".
Example case_correction : decision (checkProgram source_correction) = Some InvalidCorrection.
Proof. vm_compute. reflexivity. Qed.
Definition source_move := "type T is int @uses(1);fn main(){let mut x:T=1;x=x;}".
Example case_move : decision (checkProgram source_move) = Some OwnershipConflict.
Proof. vm_compute. reflexivity. Qed.
Definition source_model := "fn main(){print(odds {1 / ?int[0..1] == 1});}".
Example case_model : decision (checkProgram source_model) = Some BadOdds.
Proof. vm_compute. reflexivity. Qed.
Definition source_return := "fn f(b:bool)->int{if(b){return 1;}}fn main(){}".
Example case_return : decision (checkProgram source_return) = Some MissingReturn.
Proof. vm_compute. reflexivity. Qed.
Definition source_budget := "fn main(){for(i in int[1..2]){print(i);}}".
Example case_budget : decision (check03 Executable allFeatures (Some 1%Z) source_budget) = Some ResourceLimit.
Proof. vm_compute. reflexivity. Qed.

Definition whereAt r :=
  match r with
  | Refused _ span | Incomplete _ span _ _ => Some span
  | _ => None end.
Example first_unresolved : whereAt (checkProgram source_unknown) = Some (16,21).
Proof. vm_compute. reflexivity. Qed.
Example later_unresolved : whereAt (checkProgram source_order) = Some (27,34).
Proof. vm_compute. reflexivity. Qed.
Example second_read : whereAt (checkProgram source_read) = Some (51,52).
Proof. vm_compute. reflexivity. Qed.
Example protected_read : whereAt (checkProgram source_secret1) = Some (55,56) /\
  whereAt (checkProgram source_secret2) = Some (55,56).
Proof. vm_compute. auto. Qed.
Example closing_brace : whereAt (checkProgram source_return) = Some (34,35).
Proof. vm_compute. reflexivity. Qed.
Example reserved_read : whereAt (checkProgram source_move) = Some (49,50).
Proof. vm_compute. reflexivity. Qed.
Example second_move : checkProgram source_loop2 =
  Refused (Issue InvalidState [FunctionSite "main";StatementSite 2; LoopSite; RankSite 1%Z;
      NameSite "t"] "" None None) (71,72).
Proof. vm_compute. reflexivity. Qed.
Example first_bad_rank :
  match explain "type D is int[0..9];fn main(){for(i in int[0..11]){let d:D=i;}}" with
  | Some d => In (RankSite 10%Z) (location d) | None => False end.
Proof. vm_compute. tauto. Qed.
Example finite_count : trace source_cover = Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example one_move_runs : trace source_loop1 = Some (Some Unit,[]).
Proof. vm_compute. reflexivity. Qed.
Example disabled_site :
  whereAt (check03 Executable core None source_disabled) = Some (26,30).
Proof. vm_compute. reflexivity. Qed.
Example required_ranks : check03 Executable allFeatures (Some 1%Z) source_budget =
  Incomplete ResourceLimit (10,13) (Some 1%Z) (Some 2%Z).
Proof. vm_compute. reflexivity. Qed.
Example sufficient_ranks : decision (check03 Executable allFeatures (Some 2%Z) source_budget) = None.
Proof. vm_compute. reflexivity. Qed.
Example core_lifetime : decision (check03 Executable core None source_loop1) = Some UnsupportedExtension.
Proof. vm_compute. reflexivity. Qed.
Example core_transition :
  decision (check03 Executable core None "fn main(){print(typeof(1));}") = Some UnsupportedExtension.
Proof. vm_compute. reflexivity. Qed.
Example no_main : checkDeclarations "type Small is int[1..10];" = CheckedFragment.
Proof. vm_compute. reflexivity. Qed.
Example fragment_entry :
  checkDeclarations "fn main(x:int){print(x);}" = CheckedFragment.
Proof. vm_compute. reflexivity. Qed.
Example mode_distinction : decision (checkProgram "fn main(x:int){print(x);}") = Some InvalidEntry.
Proof. vm_compute. reflexivity. Qed.
Example sibling_order : why "fn main(){print(1/0,missing);}" = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Example nested_order : why "fn main(){if(true){print(1/0);print(missing);}}" = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Example returned_arm :
  checkFile "fn f(b:bool)->int{if(true){return 1;}}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example dormant_write : checkFile "fn f(d:int){if(false){let x:int[0]=d;}}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example dormant_constant : why "fn f(){if(false){let x:int[0]=1;}}fn main(){}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example dormant_mismatch : why "fn f(d:bool){if(false){let x:int[0]=d;}}fn main(){}" = Some WrongType.
Proof. vm_compute. reflexivity. Qed.
Example reinitialized : checkFile
  "type T is int @uses(1);fn main(){let mut x:T=1;for(i in int[1..2]){let y:T=x;x=1;}}" = true.
Proof. vm_compute. reflexivity. Qed.
Example empty_preserves_facts : checkFile
  "fn main(){let mut n:int=0;for(i in int[2..1]){n+=i;}let z:int[0]=n;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example accumulated_value : trace
  "fn main(){let mut n:int=0;for(i in int[1..2]){n+=i;}let y:int[3]=n;print(y);}" =
  Some (Some Unit,[[Int 3]]).
Proof. vm_compute. reflexivity. Qed.
Example first_rank_returns : trace
  "fn f()->int{for(i in int[1..2]){return i;}}fn main(){print(f());}" =
  Some (Some Unit,[[Int 1]]).
Proof. vm_compute. reflexivity. Qed.
Example utf8_comment : whereAt (checkProgram "/*囲*/fn main(){print(first,second);}") =
  Some (23,28).
Proof. vm_compute. reflexivity. Qed.
Example diagnostic_example :
  whereAt (checkDeclarations "fn display(x: int[1..100]) {
    let small: int[0..50] = x;
}") = Some (37,42).
Proof. vm_compute. reflexivity. Qed.
Example huge_sum : checkFile
  "fn main(){let mut n:int=0;for(i in int[-99999999999999999999..99999999999999999999]){n+=i;}let z:int[0]=n;}" = true.
Proof. vm_compute. reflexivity. Qed.
Example negative_sum : trace
  "fn main(){let mut n:int=10;for(i in int[-4..2]){n-=i;}let z:int[17]=n;print(z);}" =
  Some (Some Unit,[[Int 17]]).
Proof. vm_compute. reflexivity. Qed.

Require Import ModelReport.
Example modeled_zero : match checkProgram source_model with
  | Refused d (16,20) => modelNote source_model d = Some ([Int 0],ZeroDivisor)
  | _ => False end.
Proof. vm_compute. reflexivity. Qed.
Example later_modeled_zero : let s := "fn main(){print(odds{1 / ?int[-1..1] == 1});}" in
  match checkProgram s with
  | Refused d _ => modelNote s d = Some ([Int 0],ZeroDivisor)
  | _ => False end.
Proof. vm_compute. reflexivity. Qed.
Example independent_draw_order : let s := "fn main(){print(odds{?int[4..5] / ?int[-1..1] == 1});}" in
  match checkProgram s with
  | Refused d _ => modelNote s d = Some ([Int 4;Int 0],ZeroDivisor)
  | _ => False end.
Proof. vm_compute. reflexivity. Qed.
Example repeated_function :
  whereAt (checkProgram "fn f(){}fn f(){}fn main(){}") = Some (11,12) /\
  decision (checkProgram "fn f(){}fn f(){}fn main(){}") = Some DuplicateBinding.
Proof. vm_compute. auto. Qed.
Example alias_cycle :
  decision (checkProgram "type A is B;type B is C;type C is A;fn main(){}") = Some DependencyCycle.
Proof. vm_compute. reflexivity. Qed.
Example illegal_byte :
  whereAt (checkProgram "fn main(){#}") = Some (10,11).
Proof. vm_compute. reflexivity. Qed.
Example disabled_inside_comment :
  check03 Fragment core None "/* @uses(0) odds {true} */ type T is int;" = CheckedFragment.
Proof. vm_compute. reflexivity. Qed.

Example exhausted_initializer :
  let a := "type T is int @uses(1);fn main(){let x:T=5;print(x);print(1/(x-5));}" in
  let b := "type T is int @uses(1);fn main(){let x:T=6;print(x);print(1/(x-5));}" in
  decision (checkProgram a) = Some DeniedAccess /\ diagnose03 a = diagnose03 b.
Proof. vm_compute. auto. Qed.
Example joined_bounds : checkFile
  "fn f(b:bool){let mut x:int=0;if(b){x=1;}else{x=2;}let y:int[1..2]=x;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example disjoint_join : why
  "fn f(b:bool){let mut x:int=0;if(b){x=1;}else{x=3;}let y:int[2]=x;}fn main(){}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example exhausted_argument : why
  "type T is int @uses(1);fn f(x:T){print(x,x);}fn main(){let v:T=1;f(v);}" = Some DeniedAccess.
Proof. vm_compute. reflexivity. Qed.
Example after_exit : checkFile
  "fn f(d:int){return;let x:int[0]=d;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example constant_after_exit : why
  "fn f(d:int){return;let x:int[0]=1;}fn main(){}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example excluded_else : checkFile
  "type T is int[0..9];fn f(x:int){if(!(x in T)){return;}let t:T=x;}fn main(){}" = true.
Proof. vm_compute. reflexivity. Qed.
Example moved_access_span : whereAt (checkProgram
  "type T is int @uses(1);fn main(){let t:T=1;let y:T=t;print(t);}") = Some (59,60).
Proof. vm_compute. reflexivity. Qed.
Example argument_access_span : whereAt (checkProgram
  "type T is int @uses(1);fn f(x:T){print(x,x);}fn main(){let v:T=1;f(v);}") = Some (41,42).
Proof. vm_compute. reflexivity. Qed.
Example unresolved_annotation : whereAt (checkProgram
  "fn main(){let x:Unknown=1;}") = Some (16,23).
Proof. vm_compute. reflexivity. Qed.

Definition pairedSource :=
  "fn f(b:bool){let mut x:int=0;let mut y:int=0;if(b){x=1;y=1;}else{x=2;y=2;}let z:int[0]=x-y;}fn main(){}".
Definition crossedSource :=
  "fn f(b:bool){let mut x:int=0;let mut y:int=0;if(b){x=1;y=2;}else{x=2;y=1;}let z:int[0]=x-y;}fn main(){}".
Example paired_join : decision (checkProgram pairedSource) = None.
Proof. vm_compute. reflexivity. Qed.
Example crossed_join : decision (checkProgram crossedSource) = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example mixed_join : decision (checkProgram
  "fn f(b:bool){let mut x:int=0;let mut y:int=0;if(b){x=1;y=1;}else{x=2;y=1;}let z:int[0]=x-y;}fn main(){}") =
  Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example paired_run : trace
  "fn f(b:bool){let mut x:int=0;let mut y:int=0;if(b){x=1;y=1;}else{x=2;y=2;}let z:int[0]=x-y;print(x,z);}fn main(){f(true);f(false);}" =
  Some (Some Unit,[[Int 1;Int 0];[Int 2;Int 0]]).
Proof. vm_compute. reflexivity. Qed.

(* Source locations must survive nested arguments, repeated operators and
   failed dependencies. These variations are independent of the shared corpus. *)
Definition primaryAt s :=
  match check03 Executable core None s with
  | Refused d span => Some (stableCode (cause d),span)
  | _ => None end.
Example constructor_expression_span :
  primaryAt "type H is int[0..1];fn main(){print(0,H(1 /*hi*/ + 1));}" =
    Some ("ConstraintViolation",(40,52)).
Proof. vm_compute. reflexivity. Qed.
Example observed_expression_span :
  primaryAt "type H is int[0..1];fn main(){let h:H=H(1);print(base(h),h + 2);}" =
    Some ("ConstraintViolation",(57,62)).
Proof. vm_compute. reflexivity. Qed.
Example repeated_divisor :
  primaryAt "fn main(){let mut x:int=0;print(1/x,2/0);}" = Some ("ZeroDivisor",(37,38)).
Proof. vm_compute. reflexivity. Qed.
Example flow_on_left :
  primaryAt "fn main(){let mut x:int=1;print(x/0,2%0);}" = Some ("ZeroDivisor",(37,38)).
Proof. vm_compute. reflexivity. Qed.
Example unbound_initializer :
  primaryAt "fn main(){let value:int = value;}" = Some ("UnknownName",(26,31)).
Proof. vm_compute. reflexivity. Qed.
Example alias_root :
  primaryAt "type A is B; type B is NoSuchType; fn main(){}" = Some ("UnknownType",(23,33)).
Proof. vm_compute. reflexivity. Qed.
Example declaration_phase_order :
  primaryAt "type A is int=>wrap;type B is NoSuch;fn main(){}" = Some ("UnknownType",(30,36)).
Proof. vm_compute. reflexivity. Qed.
Example invalid_named_range :
  primaryAt "type Alias is bool; type Flag is Alias[0..1]; fn main(){}" =
    Some ("InvalidDeclaration",(38,44)).
Proof. vm_compute. reflexivity. Qed.
Example type_in_value_position :
  primaryAt "type Port is int;fn main(){print(Port);}" = Some ("InvalidOperation",(33,37)).
Proof. vm_compute. reflexivity. Qed.
Example incompatible_categories :
  primaryAt "fn main(){print(true+1);}" = Some ("InvalidOperation",(20,21)).
Proof. vm_compute. reflexivity. Qed.
Example incompatible_nominals :
  primaryAt "type M is int;type S is int;fn main(){print(M(1)+S(2));}" = Some ("WrongType",(48,49)).
Proof. vm_compute. reflexivity. Qed.
Example non_boolean_guard_span :
  primaryAt "fn main(){if(1){print(1);}}" = Some ("WrongType",(13,14)).
Proof. vm_compute. reflexivity. Qed.
Example else_if_non_boolean_guard_span :
  primaryAt "fn main(){if(false){}else if(1){print(1);}}" = Some ("WrongType",(29,30)).
Proof. vm_compute. reflexivity. Qed.
Example unbounded_draw_span :
  primaryAt "fn main(){print(?int);}" = Some ("InvalidDomain",(16,17)).
Proof. vm_compute. reflexivity. Qed.
Example invalid_escape_after_valid :
  primaryAt "fn main(){print(""ok\nx\q"");}" = Some ("InvalidToken",(16,24)).
Proof. vm_compute. reflexivity. Qed.
Example malformed_utf8_prefixes :
  invalidWidth [240;144;128;32]%Z = 3 /\ invalidWidth [237;160;128]%Z = 1 /\
  invalidWidth [224;128;128]%Z = 1 /\ invalidWidth [226;130]%Z = 2.
Proof. vm_compute. auto. Qed.
Example repeated_constructor :
  primaryAt " type H is int[0..1];fn main(){print(H(0), H(1+1));}" =
    Some ("ConstraintViolation",(45,48)).
Proof. vm_compute. reflexivity. Qed.
Example flow_through_alias :
  primaryAt "fn main(){let mut x:int=0;let y:int=x;print(1/y,2/0);}" = Some ("ZeroDivisor",(49,50)).
Proof. vm_compute. reflexivity. Qed.
Example annotated_constructor :
  primaryAt "type H is int[0..1]; fn main(){let x:H=H(2);}" = Some ("ConstraintViolation",(41,42)).
Proof. vm_compute. reflexivity. Qed.
Example repeated_operand :
  primaryAt "type H is int[0..1];fn main(){print(H(0)+H(2));}" = Some ("ConstraintViolation",(43,44)).
Proof. vm_compute. reflexivity. Qed.
Example independent_product :
  primaryAt "type H is int[0..1];fn main(){print((1/0)+2*true);}" =
    Some ("InvalidOperation",(43,44)).
Proof. vm_compute. reflexivity. Qed.
Example alias_constructor_phase :
  primaryAt "type H is int[0..1];fn main(){let mut x:int=2;let y:int=x;print(H(y));print(1/0);}" =
    Some ("ZeroDivisor",(77,78)).
Proof. vm_compute. reflexivity. Qed.
Example flow_candidate_span :
  primaryAt "type H is int[0..1];fn main(){let mut x:int=2;print(H(x));}" =
    Some ("ConstraintViolation",(54,55)).
Proof. vm_compute. reflexivity. Qed.
Example flow_assignment_span :
  primaryAt "type H is int[0..1];fn main(){let mut x:int=2;let mut a:H=0;a=x;}" =
    Some ("ConstraintViolation",(60,61)).
Proof. vm_compute. reflexivity. Qed.
Example annotation_constructor_and_value :
  primaryAt "type H is int[0..1];fn main(){let a:H=H(H);}" =
    Some ("InvalidOperation",(40,41)).
Proof. vm_compute. reflexivity. Qed.
Example nested_unary_failure :
  primaryAt "type H is int[0..1];fn main(){print(-(-true));}" =
    Some ("InvalidOperation",(38,39)).
Proof. vm_compute. reflexivity. Qed.
Example transitive_failed_dependency :
  primaryAt "type H is int[0..1];fn main(){let a:int=1/0;let b:int=a;print(b,missing);}" =
    Some ("UnknownName",(64,71)).
Proof. vm_compute. reflexivity. Qed.
Example suppressed_dependency :
  primaryAt "type H is int[0..1];fn main(){let a:int=1/0;let b:int=a;print(b);}" =
    Some ("ZeroDivisor",(41,42)).
Proof. vm_compute. reflexivity. Qed.
Example binary_and_unary_minus :
  primaryAt "type H is int[0..1];fn main(){print(1/0- -true);}" =
    Some ("InvalidOperation",(41,42)).
Proof. vm_compute. reflexivity. Qed.
Example grammar_first_unexpected_token :
  primaryAt "fn main(){print(1)}" =
    Some ("SyntaxError",(18,19)).
Proof. vm_compute. reflexivity. Qed.
Example grammar_premature_end :
  primaryAt "fn main(){print(int" =
    Some ("SyntaxError",(19,19)).
Proof. vm_compute. reflexivity. Qed.
Example cycle_before_unknown :
  primaryAt "type X is Y;type Y is X;type Z is Bad;fn main(){}" =
    Some ("DependencyCycle",(5,6)).
Proof. vm_compute. reflexivity. Qed.
Example forward_error_before_duplicate :
  primaryAt "type X is Y;type Y is Bad;type X is Z;fn main(){}" =
    Some ("UnknownType",(22,25)).
Proof. vm_compute. reflexivity. Qed.
