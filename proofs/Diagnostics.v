(* Checks expose either the actual procedures for execution or the first
   failed obligation. The Boolean interface is retained for callers. *)
From Coq Require Import List String Bool ZArith.
Require Import Kakoi Scanning Spans SpanLaws ModuleCheck Schema Values Expressions
  Declarations Modules BoundLaws WriteLaws ModuleTests Formatting Correspondence Verdicts.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Definition diagnosticOf {A} (r:diagnosed A) :=
  match r with Accepted _ => None | Rejected issue => Some issue end.
Definition explain s := diagnosticOf (checkFileDetailed s).
Definition why s := option_map cause (explain s).
Definition violations d :=
  match possibleSet d,expectedSet d with
  | Some xs,Some ys => Some (diffZ xs ys)
  | _,_ => None end.
Theorem inspect_success depth source fs :
  inspect depth source = Accepted fs <-> resolvedAt depth source fs.
Proof.
  rewrite <- resolution_exact. unfold loadModule. destruct (inspect _ _);cbn;intuition congruence.
Qed.
Theorem verdict_exact source : checkFile source = true <-> explain source = None.
Proof.
  unfold checkFile,typeCheck,acceptsModule,loadModule,explain,checkFileDetailed.
  destruct (inspect _ _);cbn;intuition congruence.
Qed.
Theorem rejection_exact source : checkFile source = false <->
  exists! d, explain source = Some d.
Proof.
  unfold checkFile,typeCheck,acceptsModule,loadModule,explain,checkFileDetailed.
  destruct (inspect _ _) as [fs|d];cbn.
  - split;[discriminate|intros [a [A _]];discriminate].
  - split;[intros _;exists d;split;congruence|auto].
Qed.
Theorem failure_cannot_execute depth source d :
  inspect depth source = Rejected d -> checkedProgram depth source = None.
Proof. unfold checkedProgram,loadModule. now intros ->. Qed.
Theorem success_certificate depth source fs :
  inspect depth source = Accepted fs ->
  checkedProgram depth source = Some (map lower fs) /\ safeExecution (map lower fs) /\
  agreement depth source.
Proof.
  intro E. assert (H:checkedProgram depth source = Some (map lower fs)).
  { unfold checkedProgram,loadModule. now rewrite E. }
  split;[exact H|split;[exact (proj2 (program_sound depth source H))|]].
  apply checker_agreement. unfold typeCheck,acceptsModule,loadModule. now rewrite E.
Qed.
Theorem withheld ts d : hasRestrictions ts = true ->
  possibleSet (protect ts d) = None /\ violations (protect ts d) = None /\
  cause (protect ts d) = cause d /\ expectedName (protect ts d) = expectedName d.
Proof. unfold protect. intros ->. repeat split;reflexivity. Qed.
Theorem restricted_file depth s ts d :
  recognizeFile depth s = Some ts -> hasRestrictions ts = true ->
  inspect depth s = Rejected d -> possibleSet d = None /\ violations d = None.
Proof.
  intros R H. unfold inspect. rewrite R. destruct (resolveDetailed _ _) as [fs|e].
  - destruct (checkModule fs);[destruct (_ && _)|];inversion 1;subst;auto.
  - inversion 1;subst. destruct (withheld ts e H) as [A [B _]]. auto.
Qed.
Theorem difference_report d xs ys z :
  possibleSet d = Some xs -> expectedSet d = Some ys ->
  exists zs, violations d = Some zs /\
  (inclZ z zs = true <-> inclZ z xs = true /\ inclZ z ys = false).
Proof. unfold violations. intros -> ->. exists (diffZ xs ys). split;[reflexivity|apply difference_exact]. Qed.
Theorem write_failure explicit d a err :
  checkWrite explicit d a = Rejected err ->
  finishAt explicit d a = None /\ err = writeIssue d a (rangeOf a).
Proof. unfold checkWrite. destruct (finishAt _ _ _);inversion 1;auto. Qed.
Theorem strict_range_report explicit d a xs ys err :
  ordinaryMatch d a = true -> strictDestination d = true ->
  known a = None -> rangeOf a = Some xs -> plainSpan d = Some ys ->
  nonemptySpans xs -> checkWrite explicit d a = Rejected err ->
  match cause err with
  | ConstraintViolation => outside xs ys /\ ~insideBoth xs ys
  | MissingEvidence => outside xs ys /\ insideBoth xs ys
  | _ => False end.
Proof.
  intros O S K X Y F H. pose proof (strict_write_exact explicit d a xs ys O S K X Y F) as R.
  rewrite H in R. exact (proj2 (proj2 R)).
Qed.

Definition decimalNat i := decimalText (Z.of_nat i).
Definition heading r :=
  match r with
  | ScanFailure => "Invalid encoding, token or literal"
  | SyntaxOrDepth n => "Syntax not recognized at depth " ++ decimalNat n
  | DepthLimit => "Elaboration depth exhausted"
  | BadDeclaration => "Invalid or unresolved declaration"
  | UnknownName => "Unknown name" | UnknownType => "Unknown type"
  | DuplicateBinding => "Duplicate binding" | NotMutable => "Immutable binding"
  | WrongType => "Incompatible types" | WrongArity => "Incorrect argument count"
  | InvalidExpression => "Invalid expression" | InvalidStatement => "Invalid statement"
  | InvalidAggregate => "Invalid aggregate" | InvalidIndex => "Invalid index"
  | InvalidOperation => "Invalid operation" | ZeroDivisor => "Constant zero divisor"
  | InvalidDomain => "Unsupported or invalid domain" | BadOdds => "Invalid probability expression"
  | ConstraintViolation => "Constraint violation" | MissingEvidence => "Cannot prove constraint"
  | PredicateError => "Constraint evaluation failed" | InvalidCorrection => "Invalid correction"
  | MissingReturn => "Missing return" | InvalidEntry => "Invalid main signature"
  | InvalidFlow => "Invalid control flow, type or binding state"
  | InvalidState => "Binding is not live"
  | OwnershipConflict => "Conflicting ownership transfer"
  | InvalidOrigin => "Unproven family origin"
  | InvalidPolicy => "Invalid boundary policy"
  | InvalidEffect => "Forbidden effect"
  | InvalidEncoding => "Invalid UTF-8"
  | InvalidToken => "Invalid token"
  | SyntaxError => "Syntax error"
  | UnsupportedExtension => "Disabled extension"
  | DependencyCycle => "Cyclic dependency"
  | ResourceLimit => "Resource limit reached"
  | DeniedAccess => "Permission check failed" | BindingConflict => "Name is not callable"
  end%string.
Definition placeName c :=
  match c with
  | FunctionSite x => "fn " ++ x | StatementSite n => "statement " ++ decimalNat n
  | LocalSite x => "binding " ++ x | ParameterSite x => "parameter " ++ x
  | CallSite x | CallAt x _ => "call " ++ x | ReturnSite => "return"
  | PrintSite n => "print argument " ++ decimalNat n | FieldSite x => "field " ++ x
  | ElementSite n => "element " ++ decimalNat n | ThenSite => "then" | ElseSite => "else"
  | LoopSite => "loop" | GuardSite => "condition" | OddsSite => "odds"
  | RankSite j => "rank " ++ decimalText j | FlowSite => "flow"
  | NameSite x | NameAt x _ => "name " ++ x
  | OperatorSite op _ _ => "operator " ++ op
  | ClauseSite x _ _ => "declaration " ++ x end%string.
Definition intervalText (p:Z*Z) :=
  if Z.eqb (fst p) (snd p) then decimalText (fst p)
  else (decimalText (fst p) ++ ".." ++ decimalText (snd p))%string.
Definition spanText xs := ("[" ++ String.concat " | " (map intervalText xs) ++ "]")%string.
Definition detail label s :=
  match s with Some xs => ("  " ++ label ++ " " ++ spanText xs)%string | _ => "" end.
(* Evidence affects ordering only. It is not a source location. *)
Definition sourcePath d :=
  filter (fun c => match c with FlowSite => false | _ => true end) (location d).
Definition renderIssue d :=
  let loc := match sourcePath d with
    | [] => "" | path => (String.concat " / " (map placeName path) ++ "  ")%string end in
  let dst := match expectedName d with "" => "" | name => ("  expected " ++ name)%string end in
  (loc ++ heading (cause d) ++ dst ++ detail "allowed" (expectedSet d) ++
    detail "inferred" (possibleSet d) ++ detail "outside" (violations d))%string.
Definition message s :=
  match explain s with None => "Accepted" | Some d => renderIssue d end.
