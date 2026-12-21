(* Range evidence is available before the Boolean file verdict discards
   the failing obligation. Recover it at an annotated leading write. *)
From Coq Require Import List String Bool ZArith.
Require Import Kakoi Scanning Spans SpanLaws Schema SourceTypes Values Expressions
  Declarations Modules BoundLaws ModuleTests.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.

Definition leadingBounds depth src functionName :=
  let? ts := recognizeFile depth src in
  let? (ds,fs) := Declarations.collect depth ts in
  let? h := lookup fs functionName in
  match sourceBody h with
  | Name "let"::Name _::Mark ":"::more
  | Name "var"::Name _::Mark ":"::more =>
    let? (dst,r) := readType ds more in
    let? inputs := mark "=" r in
    let? (a,after) := parseDestination (Some dst)
      (parseExpr depth ds fs [parameterScope (formals h)] 1) inputs in
    let? _ := mark ";" after in
    match belowAct (info dst),aboveAct (info dst) with
    | Strict,Strict =>
      if anonymous (label a) || String.eqb (nominal (label a)) (nominal dst) then
        let? xs := rangeOf a in let? ys := plainSpan dst in Some (xs,ys)
      else None
    | _,_ => None end
  | _ => None end.
Definition leadingEvidence depth src name :=
  option_map (fun p => evidence (fst p) (snd p)) (leadingBounds depth src name).
Theorem leading_exact depth src name xs ys r :
  leadingBounds depth src name = Some (xs,ys) -> nonemptySpans xs ->
  leadingEvidence depth src name = Some r ->
  match r with
  | Proven => forall z, inclZ z xs = true -> inclZ z ys = true
  | Disjoint => outside xs ys /\ ~insideBoth xs ys
  | Partial => outside xs ys /\ insideBoth xs ys end.
Proof.
  intros B X. unfold leadingEvidence. rewrite B. inversion 1;subst.
  exact (evidence_exact xs ys X).
Qed.

Definition definiteSource := "type Digit=int[0..9];fn main(){let d:Digit=10;}".
Definition uncertainSource := "type Digit=int[0..9];fn main(){let d:Digit=?int[0..10];}".
Definition report src := leadingEvidence (inputBudget src) src "main".
Example rejected_pair : rejects definiteSource = true /\ rejects uncertainSource = true.
Proof. vm_compute. auto. Qed.
Example different_evidence :
  report definiteSource = Some Disjoint /\ report uncertainSource = Some Partial.
Proof. vm_compute. auto. Qed.

(* Any interface factoring through the one-bit answer loses information.
   A compiler can retain evidence before projecting to that answer. *)
Theorem verdict_loses_evidence :
  ~ exists decode : bool -> option rangeDecision,
      forall s, decode (checkFile s) = report s.
Proof.
  intros [decode A]. destruct different_evidence as [X Y].
  rewrite <- A in X,Y.
  assert (H: checkFile definiteSource = checkFile uncertainSource) by (vm_compute;reflexivity).
  congruence.
Qed.
