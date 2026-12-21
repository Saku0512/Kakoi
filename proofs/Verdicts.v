(* A diagnostic travels with a failed derivation. Locations are paths
   in the source, with one-based statements and zero-based array indices. *)
From Coq Require Import List Bool String ZArith.
Require Import Kakoi Domains Spans SpanLaws ModuleCheck Rules Schema Values BoundLaws.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Inductive reason :=
| ScanFailure | SyntaxOrDepth (depth:nat) | DepthLimit
| BadDeclaration | UnknownName | UnknownType | DuplicateBinding | NotMutable
| WrongType | WrongArity | InvalidExpression | InvalidStatement | InvalidAggregate
| InvalidIndex | InvalidOperation | ZeroDivisor | InvalidDomain | BadOdds
| ConstraintViolation | MissingEvidence | PredicateError | InvalidCorrection
| MissingReturn | InvalidEntry | InvalidFlow | DeniedAccess | BindingConflict
| InvalidState | OwnershipConflict | InvalidOrigin | InvalidEffect | InvalidPolicy
| InvalidEncoding | InvalidToken | SyntaxError | UnsupportedExtension | DependencyCycle
| ResourceLimit.
Inductive contextPart :=
| FunctionSite (name:string) | StatementSite (ordinal:nat)
| LocalSite (name:string) | ParameterSite (name:string) | CallSite (name:string)
| ReturnSite | PrintSite (position:nat) | FieldSite (name:string) | ElementSite (i:nat)
| RankSite (rank:Z) | NameSite (name:string) | ThenSite | ElseSite | LoopSite | GuardSite | OddsSite
| FlowSite | NameAt (identifier:string) (remaining:nat)
| CallAt (callee:string) (remaining:nat)
| OperatorSite (op:string) (remaining:nat) (flow:bool)
| ClauseSite (owner:string) (offset count:nat).
Record diagnostic := Issue {
  cause : reason; location : list contextPart; expectedName : string;
  expectedSet : option spans; possibleSet : option spans }.
Inductive diagnosed (A:Type) := Accepted (value:A) | Rejected (issue:diagnostic).
Arguments Accepted {A} _.
Arguments Rejected {A} _.
Notation "'let!' x ':=' a 'in' b" :=
  (match a with Accepted x => b | Rejected err => Rejected err end)
  (at level 200, x pattern, a at level 100, b at level 200, right associativity).
Definition refusal {A} r : diagnosed A := Rejected (Issue r [] "" None None).
Definition demand {A} r (v:option A) : diagnosed A :=
  match v with Some a => Accepted a | None => refusal r end.
Definition projectResult {A} (v:diagnosed A) :=
  match v with Accepted a => Some a | Rejected _ => None end.
Definition pushSite s e :=
  Issue (cause e) (s::location e) (expectedName e) (expectedSet e) (possibleSet e).
Definition withinSite {A} s (v:diagnosed A) :=
  match v with Accepted a => Accepted a | Rejected e => Rejected (pushSite s e) end.
Definition reportReader A := tokens -> diagnosed (A*tokens).
Definition requireMark s ts := demand InvalidStatement (mark s ts).
(* Lack of a finite cover for a filtered base supplies no proof
   of infinitude. The primitive, unfiltered domain is a different case. *)
Definition domainReason d :=
  match pool (info d),extra (info d),kind d with
  | None,Some _,Integer | None,Some _,Fraction | None,Some _,Text
  | None,Some _,Vector _ => MissingEvidence
  | _,_,_ => InvalidDomain end.
Definition domainCheck {A} d (answer:option A) : diagnosed A :=
  demand (domainReason d) answer.
Definition strictDestination d :=
  match belowAct (info d),aboveAct (info d) with Strict,Strict => true | _,_ => false end.
Definition ordinaryMatch d a :=
  (anonymous (label a) || String.eqb (nominal (label a)) (nominal d)) &&
  eqTy (eraseWidth (kind (label a))) (eraseWidth (kind d)).
Definition rangeReason xs ys :=
  match evidence xs ys with Disjoint => ConstraintViolation
    | Partial => MissingEvidence | Proven => InvalidOperation end.
Definition failsCheck d v :=
  match predicate d v with Some false => true | _ => false end.
Definition ticketReason d a :=
  match tree a with
  | @Lottery ((_::_) as vs) _ _ _ =>
    if strictDestination d && forallb (failsCheck d) vs then ConstraintViolation
    else MissingEvidence
  | _ => MissingEvidence end.
Definition writeReason d a bounds :=
  if ordinaryMatch d a then
    match known a with
    | Some v => match predicate d v with
      | None => PredicateError
      | Some true => InvalidOperation
      | Some false => match actionFor d v with
        | Strict => ConstraintViolation | _ => InvalidCorrection end end
    | None => match bounds,plainSpan d with
      | Some xs,Some ys => if strictDestination d then rangeReason xs ys else MissingEvidence
      | _,_ => ticketReason d a end end
  else WrongType.
Definition writeIssue d a bounds :=
  Issue (writeReason d a bounds) [] (nominal d) (plainSpan d) bounds.
Definition checkWrite explicit d a :=
  match finishAt explicit d a with
  | Some v => Accepted v
  | None => Rejected (writeIssue d a (rangeOf a)) end.
Definition checkObservation a :=
  if pending a then checkWrite false (label a) a else Accepted a.
Fixpoint visit {A B} (f:A -> diagnosed B) xs :=
  match xs with [] => Accepted []
  | x::more => let! y := f x in let! ys := visit f more in Accepted (y::ys) end.
Lemma write_projection exp d a :
  projectResult (checkWrite exp d a) = finishAt exp d a.
Proof. unfold checkWrite. destruct (finishAt _ _ _);reflexivity. Qed.
Lemma observation_projection a : projectResult (checkObservation a) = observe a.
Proof. unfold checkObservation,observe. destruct (pending a);[apply write_projection|reflexivity]. Qed.
Lemma context_projection {A} c (x:diagnosed A) :
  projectResult (withinSite c x) = projectResult x.
Proof. destruct x;reflexivity. Qed.
Lemma context_preserves_reason c e : cause (pushSite c e) = cause e.
Proof. reflexivity. Qed.
Lemma first_failure {A B} (f:A -> diagnosed B) x more e :
  f x = Rejected e -> visit f (x::more) = Rejected e.
Proof. cbn. now intros ->. Qed.
