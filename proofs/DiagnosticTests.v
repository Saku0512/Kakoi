From Coq Require Import List String Bool ZArith.
Require Import Modules Verdicts Diagnostics.
Import ListNotations.
Open Scope string_scope.
Example diag_literal : why
  "type Digit is int[0..9];fn main(){let d:Digit=10;}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_draw : why
  "type Digit is int[0..9];fn main(){let d:Digit=?int[0..10];}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_narrow : why
  "type Digit is int[0..9];fn main(){let d:Digit=?int[0..9];print(d);}" = None.
Proof. vm_compute. reflexivity. Qed.
Example diag_display : why
  "fn display(x:int[1..100]){let small:int[0..50]=x;}fn main(){}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_later : why
  "type D is int[0..9];fn main(){let x:int=10;let d:D=x;}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_loop : why
  "type D is int[0..9];fn main(){for(i in int[0..11]){let d:D=i;}}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_assign : why
  "type D is int[0..9];fn main(){let mut d:D=2;d=?int[8..11];}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_compound : why
  "type D is int[0..9];fn main(){let mut d:D=9;d+=1;}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_nested : why
  "type D is int[0..9];fn main(){if(true){let d:D=10;}}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_argument : why
  "type D is int[0..9];fn accept(d:D){}fn main(){accept(?int[1..10]);}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_inner_call : why
  "type D is int[0..9];fn accept(d:D)->int{return 1;}fn main(){print(1+accept(10));}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_returns : why
  "type D is int[0..9];fn f(x:int)->D{return x;}fn main(){}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_constructor : why
  "type D is int[0..9];fn main(){print(D(12));}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_record : why
  "type D is int[0..9];type R is struct{item:D;};fn main(){let x:R={item:?int[0..10]};}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_array : why
  "type D is int[0..9];fn main(){let x:array<D>=[1,10];}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_nested_items : why
  "type D is int[0..9];type R is struct{item:array<D>;};fn main(){let x:R={item:([1,10])};}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_zero : why
  "fn main(){print(false&&(1/0==0));}" = Some ZeroDivisor.
Proof. vm_compute. reflexivity. Qed.
Example diag_wrong : why
  "type D is int[0..9];fn main(){let d:D=""10"";}" = Some WrongType.
Proof. vm_compute. reflexivity. Qed.
Example diag_name : why
  "fn main(){print(missing);}" = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Example diag_immutable : why
  "fn main(){let x:int=1;x=2;}" = Some NotMutable.
Proof. vm_compute. reflexivity. Qed.
Example diag_repeated : why
  "fn main(){let x:int=1;let x:int=2;}" = Some DuplicateBinding.
Proof. vm_compute. reflexivity. Qed.
Example diag_quota : why
  "type T is int @uses(0);fn main(){let x:T=1;print(x);}" = Some DeniedAccess.
Proof. vm_compute. reflexivity. Qed.
Example diag_secret : why
  "type T is int @uses(0);type D is int[0..9];fn main(){let x:T=1729;let d:D=base(x);}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_signed : why
  "type D is int[-10..10];fn main(){let x:D=?int[-20..-11];}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_hidden : why
  "type D is int where 1/value>0;fn main(){let x:D=0;}" = Some PredicateError.
Proof. vm_compute. reflexivity. Qed.
Example diag_wrapped : why
  "type D is int[0..9]=>wrap;fn main(){let d:D=10;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example diag_strings : why
  "type Short is string[len:1..3];fn main(){let s:Short=""hello"";}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_untyped : why
  "fn f(){}" = Some InvalidEntry.
Proof. vm_compute. reflexivity. Qed.
Example diag_odds_constraint : why
  "type D is int[0..9];fn main(){print(odds{let x:D=99;x==0});}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_odds_uncertain : why
  "type D is int[0..9];fn main(){print(odds{let x:D=?int[0..10];x==0});}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_odds_zero : why
  "fn main(){print(odds{1/0==0});}" = Some ZeroDivisor.
Proof. vm_compute. reflexivity. Qed.

Definition definiteSource := "type Digit is int[0..9];fn main(){let d:Digit=10;}".
Definition uncertainSource := "type Digit is int[0..9];fn main(){let d:Digit=?int[0..10];}".
Example rejected_pair : checkFile definiteSource = false /\ checkFile uncertainSource = false.
Proof. vm_compute. auto. Qed.
Example different_evidence :
  why definiteSource = Some ConstraintViolation /\ why uncertainSource = Some MissingEvidence.
Proof. exact (conj diag_literal diag_draw). Qed.
Theorem verdict_loses_evidence :
  ~ exists decode : bool -> option reason, forall s, decode (checkFile s) = why s.
Proof.
  intros [decode A]. destruct different_evidence as [X Y].
  destruct rejected_pair as [V W]. rewrite <- A,V in X. rewrite <- A,W in Y. congruence.
Qed.
Example full_report :
  message "fn display(x:int[1..100]){let small:int[0..50]=x;}fn main(){}" =
  "fn display / statement 1 / binding small  Cannot prove constraint  allowed [0..50]  inferred [1..100]  outside [51..100]".
Proof. vm_compute. reflexivity. Qed.
Example nested_report :
  explain "type D is int[0..9];type R is struct{item:array<D>;};fn main(){let x:R={item:([1,10])};}" =
  Some (Issue ConstraintViolation [FunctionSite "main"; StatementSite 1; LocalSite "x";
    FieldSite "item"; ElementSite 1] "D" (Some [(0,9)]%Z) (Some [(10,10)]%Z)).
Proof. vm_compute. reflexivity. Qed.
Example redacted_report :
  message "type T is int @uses(0);type D is int[0..9];fn main(){let x:T=1729;let d:D=base(x);}" =
  "fn main / statement 2 / binding d  Cannot prove constraint  expected D".
Proof. vm_compute. reflexivity. Qed.
Example earlier_phase_in_later_function :
  why "fn bad(){let d:int[0..9]=?int[0..10];print(1/0);}fn main(){print(noSuchName);}" =
  Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Example malformed_token : why "fn main(){#}" = Some ScanFailure.
Proof. vm_compute. reflexivity. Qed.
Example incomplete : why "fn main(){" = Some (SyntaxOrDepth (inputBudget "fn main(){")).
Proof. vm_compute. reflexivity. Qed.
Example diag_string_all : why
  "type M is string[""A""|""B""];fn main(){let x:M=?string[""A""|""B""];}" = None.
Proof. vm_compute. reflexivity. Qed.
Example diag_string_none : why
  "type M is string[""A""|""B""];fn main(){let x:M=?string[""C""|""D""];}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_string_some : why
  "type M is string[""A""|""B""];fn main(){let x:M=?string[""A""|""C""];}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example diag_char_all : why
  "type C is char['a'..'z'];fn main(){let x:C=?char['a'..'c'];}" = None.
Proof. vm_compute. reflexivity. Qed.
Example diag_char_none : why
  "type C is char['a'..'z'];fn main(){let x:C=?char['A'..'C'];}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example diag_char_some : why
  "type C is char['a'..'z'];fn main(){let x:C=?char['A'..'c'];}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.
Example singleton_accept :
  why "type M is string[""A""|""B""];fn main(){let x:M=?string[""A""];}" = None.
Proof. vm_compute. reflexivity. Qed.
Example singleton_refuse :
  why "type M is string[""A""|""B""];fn main(){let x:M=?string[""C""];}" = Some ConstraintViolation.
Proof. vm_compute. reflexivity. Qed.
Example outside_first :
  why "type M is string[""B""|""C""];fn main(){let x:M=?string[""A""|""B""];}" = Some MissingEvidence.
Proof. vm_compute. reflexivity. Qed.

Example missing_argument :
  why "fn f(x:int){}fn main(){f();}" = Some WrongArity.
Proof. vm_compute. reflexivity. Qed.
Example extra_argument :
  why "fn f(x:int){}fn main(){f(1,2);}" = Some WrongArity.
Proof. vm_compute. reflexivity. Qed.
Example undefined_nullary :
  why "fn main(){missing();}" = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.
Example undefined_binary :
  why "fn main(){missing(1,2);}" = Some UnknownName.
Proof. vm_compute. reflexivity. Qed.

(* Constant propagation cannot use an unreadable initializer to select
   a different error, even if the payload never appeared in the text. *)
Example no_divisor_oracle : forall z, z = "1729" \/ z = "1728" ->
  message ("type T is int @uses(0);fn main(){let x:T=" ++ z ++ ";print(1/(x-1729));}") =
  "Permission check failed".
Proof. intros z [-> | ->];vm_compute;reflexivity. Qed.
Example no_refinement_oracle :
  explain "type T is int @uses(0);type D is int[0..9];fn main(){let x:T=1;let d:D=base(x);}" =
  explain "type T is int @uses(0);type D is int[0..9];fn main(){let x:T=1729;let d:D=base(x);}".
Proof. vm_compute. reflexivity. Qed.
Example observable_violation : message
  "type T is int @uses(1);type D is int[0..9];fn main(){let x:T=1729;let d:D=base(x);}" =
  "fn main / statement 2 / binding d  Constraint violation  expected D".
Proof. vm_compute. reflexivity. Qed.
Example odd_comment : message "/*a*/fn main(){/**/ /*abc*/}" = "Accepted".
Proof. vm_compute. reflexivity. Qed.
Example unterminated_comment : why "/*ab*fn main(){}" = Some ScanFailure.
Proof. vm_compute. reflexivity. Qed.
