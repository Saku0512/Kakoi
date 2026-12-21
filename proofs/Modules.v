(* A scope maps source names to lexical addresses. Local slots are unique
   even across disjoint branches. A fragment's continuation is used only
   on paths that fall through, so a return exits nested loops as well. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Formatting StaticReads.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck SourceTypes Expressions Spans Rules Declarations Permissions Contracts.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition layout := list (ty*bool).
Record fragment := Frag {
  allocated : layout; falls : bool; emit : body -> body }.
Definition empty d := Frag d true (fun k => k).
Definition followed f g :=
  Frag (allocated g) (falls f && falls g) (fun k => emit f (emit g k)).
Definition walker := scopes -> layout -> tokens -> diagnosed fragment.
Definition parameterScope (ps : fields) :=
  map (fun p => (fst (snd p), Local (fst p) (snd (snd p)) false None))
      (List.combine (seq 0 (List.length ps)) ps).
Definition forgetFacts (env:scopes) :=
  map (map (fun p => let l := snd p in
    (fst p,if mutable l then Local (index l) (localType l) true None else l))) env.
Definition withFact (env:scopes) i v :=
  map (map (fun p => let l := snd p in
    (fst p,if Nat.eqb (index l) i then Local i (localType l) (mutable l) v else l))) env.
Fixpoint limited d :=
  match d with D _ _ i cs =>
    match limits i with [] => existsb (fun p => limited (snd p)) cs | _ => true end end.
Definition transferFrom (env:scopes) x d :=
  match find (fun p => Nat.eqb x (index (snd p))) (List.concat env) with
  | Some (_,l) => String.eqb (nominal d) (nominal (localType l)) &&
    limited (localType l)
  | None => false end.
Definition sourceOwner (env:scopes) e :=
  let owner := fun x => match find (fun p => Nat.eqb x (index (snd p))) (List.concat env) with
    | Some (_,l) => if limited (localType l) then Some x else None
    | None => None end in
  match e with Get x => owner x
  | MapOne u (Get x) => match build1 u (Literal Unit) with
    | Decorated (_::_) _ => owner x | _ => None end
  | _ => None end.
Definition install env i v :=
  match tree v with
  | Get x => if transferFrom env x (label v) then Relocate x i else StoreIn i (tree v)
  | MapOne u (Get x) =>
    match build1 u (Literal Unit) with
    | Decorated (_::_) _ => if transferFrom env x (label v) then Relocate x i else StoreIn i (tree v)
    | _ => StoreIn i (tree v) end
  | Invoke id (Arg a Nil) => match sourceOwner env a with
    | Some x => PassOwner x id i | None => StoreIn i (tree v) end
  | _ => StoreIn i (tree v) end.
Definition bindLocal env d x mut v :=
  match env with
  | [] => None
  | frame::outer =>
    if absent frame x && noVoid v then
      let i := List.length d in
      let l := Local i (label v) mut (known v) in
      Some (Frag (d++[(kind (label v),true)]) true (install env i v),
            ((x,l)::frame)::outer)
    else None end.
Definition bindSource ds parse env d x mut ts :=
  let! (annotation,r) :=
    match ts with
    | Mark ":"::more => let! (t,rest) := demand UnknownType (readType ds more) in Accepted (Some t,rest)
    | _ => Accepted (None,ts) end in
  let! rhs := requireMark "=" r in
  let! (a,tail) := parseDestination annotation parse rhs in
  let! after := requireMark ";" tail in
  let! v := match annotation with Some t => checkWrite false t a
    | _ => if mut && anonymous (label a) && integral (label a) && pending a then
          Accepted (payload a) else checkObservation a end in
  let! (f,next) := demand (if noVoid v then DuplicateBinding else WrongType)
                           (bindLocal env d x mut v) in Accepted (f,next,after).
(* A conditional invalidation borrows the computed operand in place. No
   speculative write, second evaluation or second user read is needed. *)
Definition fatalAction a := match a with Invalidate => true | _ => false end.
Definition deathDecision dest v :=
  let? good := predicate dest v in Some (negb good && fatalAction (actionFor dest v)).
Definition assignmentRule (dest:desc) : writeRule.
Proof.
  let t := constr:(kind dest) in
  refine (@WriteRule (eraseWidth t) t (deathDecision dest)
     (Project (validate t (predicate dest) (repair dest))) _).
  apply Projection. intros v H. unfold validate.
  destruct (finishValue _ _ _ _) as [w| |];try exact Logic.I.
  destruct (inhabits _ _) eqn:E;[apply inhabits_ok;exact E|exact Logic.I].
Defined.
Definition mayInvalidate dst a bounds :=
  let i := info dst in let l := belowAct i in let h := aboveAct i in
  let handled := fun act => fatalAction act || corrects act in
  (anonymous (label a) || String.eqb (nominal dst) (nominal (label a))) &&
  eqTy (eraseWidth (kind dst)) (eraseWidth (kind (label a))) &&
  (fatalAction l || fatalAction h) &&
  match known a with
  | Some _ => false
  | None => if wholePolicy i then fatalAction l else
    match plainSpan dst with
    | Some [(lo,hi)] =>
      match bounds with
      | Some xs => forallb (fun p => ((lo <=? fst p)%Z || handled l) &&
                                      ((snd p <=? hi)%Z || handled h)) xs
      | _ => handled l && handled h end
    | _ => false end end.
Definition assignSource (parse : reportReader expr) env d x op ts :=
  let! l := demand UnknownName (local env x) in
  if mutable l then
    let! (a,tail) := parseDestination (Some (localType l)) parse ts in let! after := requireMark ";" tail in
    let! candidate := demand InvalidOperation (match op with
      | "=" => Some a | "+=" => infix (Math Add) (variable l) a
      | "-=" => infix (Math Sub) (variable l) a
      | _ => None end) in
    let dest := localType l in
    let i := index l in
    let compatible := (anonymous (label candidate) ||
                       String.eqb (nominal dest) (nominal (label candidate))) &&
                       eqTy (eraseWidth (kind dest)) (eraseWidth (kind (label candidate))) in
    let dies := match known candidate with
      | Some w => compatible && match deathDecision dest w with Some true => true | _ => false end
      | _ => false end in
    if dies then
      Accepted (Frag d true (fun k => Discard (tree candidate) (EndLife i k)),withFact env i None,after)
    else match finalizeAt dest candidate with
      | Some v => Accepted (Frag d true (install env i v),withFact env i (known v),after)
      | None =>
        let bounds := match op with
          | "+=" => plainSpan (inferred Add (variable l) a)
          | "-=" => plainSpan (inferred Sub (variable l) a)
          | _ => rangeOf candidate end in
        if mayInvalidate dest candidate bounds then
          Accepted (Frag d true (MayEnd i (raw candidate) (assignmentRule dest)),withFact env i None,after)
        else Rejected (writeIssue dest candidate bounds) end
  else refusal NotMutable.
Fixpoint printed i xs :=
  match xs with
  | [] => Accepted Nil
  | a::tail =>
    let! v := withinSite (PrintSite i)
      (if noVoid a then
         if eqTy (kind (label a)) Boolean then Accepted a else checkObservation a
       else refusal WrongType) in
    let! rest := printed (S i) tail in Accepted (Arg (tree v) rest) end.
Definition callStatement fuel ds fs parse env d x ts :=
  let! (args,r) := withinSite (CallSite x) (callArgs fuel ds fs x parse ts) in
  let! tail := requireMark ";" r in
  if String.eqb x "print" then
    match local env x with
    | Some _ => refusal BindingConflict
    | _ => let! es := printed 1 args in
      Accepted (Frag d true (OutputLine (renderLine (map label args)) es),env,tail) end
  else let! v := call ds fs env x args in
    let discard := Frag d true (Discard (tree v)) in
    let action := match tree v with
      | Invoke id (Arg a Nil) => match sourceOwner env a with
        | Some i => Frag (d++[(kind (label v),true)]) true (PassOwner i id (List.length d))
        | None => discard end
      | _ => discard end in
    Accepted (action,env,tail).
Definition returnSource env out (parse : reportReader expr) d ts :=
  match ts,kind out with
  | Mark ";"::tail,Nothing =>
    Accepted (Frag d false (fun _ => ExitWith (Lit Nothing Unit)),tail)
  | _,Nothing => refusal WrongType
  | _,_ => let! (a,rest) := parseDestination (Some out) parse ts in
    let! tail := requireMark ";" rest in
    let! v := checkWrite false out a in
    let code := match sourceOwner env (tree v) with
      | Some i => ReturnOwner i | None => ExitWith (tree v) end in
    Accepted (Frag d false (fun _ => code),tail) end.

Fixpoint conditional fuel ds (parse : reportReader expr) (walk : walker) env d ts
  : diagnosed (fragment*tokens)%type :=
  match fuel with
  | 0 => refusal DepthLimit
  | S k =>
    let! start := requireMark "(" ts in let! (guard,r) := withinSite GuardSite (parse start) in
    let! more := requireMark ")" r in
    if sameTy (kind (label guard)) Boolean then
      let! (yes,tail) := demand InvalidStatement (blockTokens more) in
      let test := firstn (List.length start - List.length r) start in
      let! y := withinSite ThenSite (walk ([]::refineGuard ds env true test) d yes) in
      let! (n,after) :=
        match tail with
        | Name "else"::Name "if"::rest => withinSite ElseSite (conditional k ds parse walk env (allocated y) rest)
        | Name "else"::rest => let! (no,suffix) := demand InvalidStatement (blockTokens rest) in
          let! g := withinSite ElseSite (walk ([]::refineGuard ds env false test) (allocated y) no) in Accepted (g,suffix)
        | _ => Accepted (empty (allocated y),tail) end in
      Accepted (Frag (allocated n) (falls y || falls n)
        (fun c => Cond (tree guard) (emit y c) (emit n c)),after)
    else refusal WrongType end.

(* Scratch registers can be reinitialized after a back edge. Source
   mutability is determined separately by the lexical environment. *)
Definition loopSource ds (walk:walker) env (d:layout) ts :=
  match ts with
  | Mark "("::Name x::Name "in"::r =>
    let! (t,more) := demand UnknownType (readType ds r) in let! domain := demand InvalidDomain (enumSeries t) in
    let! rest := requireMark ")" more in let! (xs,tail) := demand InvalidStatement (blockTokens rest) in
    let i := List.length d in
    let inside := [(x,Local i t false None)]::forgetFacts env in
    let! one := walk inside (d++[(kind t,true)]) xs in
    let code := fun k => Iterate i domain (limits (info t)) (emit one (Back i)) k in
    let! f := if falls one then Accepted (Frag (allocated one) true code)
      else match count domain with
      | Z0 | Zneg _ => Accepted (Frag (allocated one) true code)
      | Zpos _ => let! e := demand InvalidDomain (assertValue (kind t) (atRank domain 0%Z)) in
        Accepted (Frag (allocated one) false (fun _ => StoreIn i (addLimits (kind t) (limits (info t)) e) (emit one (Back i)))) end in
    Accepted (f,forgetFacts env,tail)
  | _ => refusal InvalidStatement end.
Definition nextStatement fuel ds fs out walk env d ts :=
  let parse := readExpression fuel ds fs env 1 in
  match ts with
  | Name "return"::r => let! (v,tail) := withinSite ReturnSite (returnSource env out parse d r) in Accepted (v,env,tail)
  | Name "if"::r => let! (v,tail) := conditional fuel ds parse walk env d r in Accepted (v,forgetFacts env,tail)
  | Name "for"::r => withinSite LoopSite (loopSource ds walk env d r)
  | Name "let"::Name x::r => withinSite (LocalSite x) (bindSource ds parse env d x false r)
  | Name "var"::Name x::r => withinSite (LocalSite x) (bindSource ds parse env d x true r)
  | Name x::Mark "("::r => callStatement fuel ds fs parse env d x r
  | Name x::Mark op::r => withinSite (LocalSite x) (assignSource parse env d x op r)
  | _ => refusal InvalidStatement end.
Fixpoint buildBlock fuel ds fs out pos env d ts : diagnosed fragment :=
  match ts,fuel with
  | [],_ => Accepted (empty d)
  | _,0 => refusal DepthLimit
  | _,S n =>
    let walk := buildBlock n ds fs out 1 in
    let! (current,after,suffix) := withinSite (StatementSite pos) (nextStatement fuel ds fs out walk env d ts) in
    let! rest := buildBlock n ds fs out (S pos) after (allocated current) suffix in
    Accepted (followed current rest) end.
Definition functionOf fuel ds fs h :=
  let inputs := map (fun p => kind (snd p)) (formals h) in
  let result := kind (returns h) in
  let! block := buildBlock fuel ds fs (returns h) 1 [parameterScope (formals h)]
                    (map (fun t => (t,false)) inputs) (sourceBody h) in
  if (negb (falls block)) || (if sameTy result Nothing then true else false) then
    Accepted (ProcDef (numberOf h) inputs result (skipn (List.length inputs) (allocated block))
           (emit block (ExitWith (Lit Nothing Unit))))
  else refusal MissingReturn.
Fixpoint functions fuel ds fs (hs : headers) :=
  match hs with
  | [] => Accepted []
  | (name,h)::tail => let! f := withinSite (FunctionSite name) (functionOf fuel ds fs h) in
      let! more := functions fuel ds fs tail in Accepted (f::more) end.
Definition resolveDetailed fuel ts :=
  let! (ds,fs) := demand BadDeclaration (Declarations.collect fuel ts) in
  let! ps := functions fuel ds fs fs in
  if contracts fs ps then Accepted ps else refusal DeniedAccess.
Definition resolve fuel ts := projectResult (resolveDetailed fuel ts).
Definition hasRestrictions ts :=
  existsb (fun t => match t with Mark "@" => true | _ => false end) ts.
Definition protect ts err :=
  if hasRestrictions ts then
    Issue (cause err) (Verdicts.location err) (expectedName err) (expectedSet err) None
  else err.
Definition invalidModule fs :=
  match callee fs 0 with
  | Some f => match params f,resultTy f with [],Nothing => InvalidFlow | _,_ => InvalidEntry end
  | None => InvalidEntry end.
Definition inspect depth source :=
  match recognizeFile depth source with
  | None => match scanFile source with
    | None => refusal ScanFailure
    | Some _ => refusal (SyntaxOrDepth depth) end
  | Some ts =>
    match resolveDetailed depth ts with
    | Rejected err => Rejected (protect ts err)
    | Accepted fs =>
      if checkModule fs then
        if prefixOK (map lower fs) && forallb (fun f => budgetsOK (code f)) fs
          then Accepted fs else refusal DeniedAccess
      else refusal (invalidModule fs) end end.
Definition loadModule depth source := projectResult (inspect depth source).
Lemma load_equation depth source : loadModule depth source =
  (let? ts := recognizeFile depth source in
   let? fs := resolve depth ts in
   if checkModule fs && prefixOK (map lower fs) && forallb (fun f => budgetsOK (code f)) fs
   then Some fs else None).
Proof.
  unfold loadModule,inspect,resolve. destruct (recognizeFile _ _) as [ts|].
  - destruct (resolveDetailed _ _) as [fs|];[|reflexivity].
    cbn [projectResult]. destruct (checkModule fs), (prefixOK (map lower fs));reflexivity ||
      (cbn [andb];destruct (forallb _ _);reflexivity).
  - destruct (scanFile source);reflexivity.
Qed.
Theorem source_sound depth source fs :
  loadModule depth source = Some fs ->
  (exists ts, recognized source ts /\ resolve depth ts = Some fs) /\ moduleSafe fs.
Proof.
  rewrite load_equation. destruct (recognizeFile _ _) eqn:R;[|discriminate].
  destruct (resolve _ _) eqn:E;[|discriminate]. destruct (_ && _) eqn:W;inversion 1;subst. apply andb_true_iff in W as [W _]. apply andb_true_iff in W as [W _].
  split;[eexists;split;[eapply recognized_file;exact R|exact E]|apply module_sound;assumption].
Qed.
Definition acceptsModule depth source :=
  match loadModule depth source with Some _ => true | _ => false end.
Definition safeSource depth source :=
  exists fs, loadModule depth source = Some fs /\ moduleSafe fs.
Theorem checker_sound depth source : acceptsModule depth source = true -> safeSource depth source.
Proof.
  unfold acceptsModule. destruct (loadModule _ _) eqn:L;[|discriminate].
  intros _. eexists. split;[exact L|exact (proj2 (source_sound depth source L))].
Qed.

(* The evaluator and both verdict interfaces share the same module. *)
Definition checkedProgram depth source :=
  option_map (map lower) (loadModule depth source).
Definition typeCheck := acceptsModule.
Lemma check_iff depth source : typeCheck depth source = true <->
  exists M, checkedProgram depth source = Some M.
Proof.
  unfold typeCheck,checkedProgram,acceptsModule.
  destruct (loadModule _ _);cbn [option_map];[split;eauto|].
  split;[discriminate|intros [? H];discriminate].
Qed.
Definition safeExecution M :=
  wellFormed M /\
  forall w delays, let a := timed M 0 w delays in
    invariant (compile M) void (pc a) /\ pc a <> Stuck /\
    (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Theorem program_sound depth source M :
  checkedProgram depth source = Some M ->
  (exists ts, recognized source ts) /\ safeExecution M.
Proof.
  unfold checkedProgram. destruct (loadModule _ _) as [fs|] eqn:L;inversion 1;subst.
  destruct (source_sound depth source L) as [[ts [R _]] S]. split;[eauto|exact S].
Qed.
Definition fileSafe depth source :=
  exists M, checkedProgram depth source = Some M /\ safeExecution M.
Theorem typecheck_sound depth source : typeCheck depth source = true -> fileSafe depth source.
Proof.
  rewrite check_iff. intros [M E]. eexists. split;[exact E|exact (proj2 (program_sound depth source E))].
Qed.

(* Static properties of resolution, independent of the erased stack code. *)
Lemma nested_lookup env x : local ([]::env) x = local env x.
Proof. reflexivity. Qed.
Lemma binding_shadows env d x mut v f next :
  bindLocal env d x mut v = Some (f,next) ->
  local next x = Some (Local (List.length d) (label v) mut (known v)).
Proof.
  destruct env as [|frame rest];[discriminate|].
  unfold bindLocal. destruct (_ && _);inversion 1;subst.
  cbn [local lookup find fst]. unfold lookup at 1. cbn [find fst].
  now rewrite String.eqb_refl.
Qed.
Lemma other_names_preserved env d x mut v f next y :
  bindLocal env d x mut v = Some (f,next) -> x <> y ->
  local next y = local env y.
Proof.
  destruct env as [|frame rest];[discriminate|].
  unfold bindLocal. destruct (_ && _);inversion 1;subst. intro N.
  cbn [local]. unfold lookup. cbn [find fst].
  rewrite (proj2 (String.eqb_neq y x) ltac:(congruence)). reflexivity.
Qed.
Theorem assigned_local_is_mutable parse env d x op ts f after rest :
  assignSource parse env d x op ts = Accepted (f,after,rest) ->
  exists l, local env x = Some l /\ mutable l = true.
Proof.
  unfold assignSource. destruct (local _ _) as [l|] eqn:L;[|discriminate].
  cbn [demand]. destruct (mutable l) eqn:M;[|discriminate].
  intros _. exists l. auto.
Qed.
Theorem checked_budgets depth source fs : loadModule depth source = Some fs ->
  forall f, In f fs -> budgetsOK (code f) = true.
Proof.
  rewrite load_equation. destruct (recognizeFile _ _);[|discriminate].
  destruct (resolve _ _);[|discriminate]. destruct (_ && _) eqn:W;inversion 1;subst.
  apply andb_true_iff in W as [_ W]. exact (proj1 (forallb_forall _ _) W).
Qed.

(* One witness chain, from the recognized bytes through the checked functions
   to the actual erased program and all schedules of the stack machine. *)
Theorem source_certificate depth source :
  typeCheck depth source = true ->
  exists ts ds hs fs,
    recognized source ts /\ Declarations.collect depth ts = Some (ds,hs) /\
    functions depth ds hs hs = Accepted fs /\ contracts hs fs = true /\
    (forall f, In f fs -> budgetsOK (code f) = true) /\
    checkedProgram depth source = Some (map lower fs) /\
    safeExecution (map lower fs).
Proof.
  intro E. destruct (checker_sound depth source E) as [fs [L S]].
  destruct (source_sound depth source L) as [[ts [R G]] _].
  unfold resolve,resolveDetailed in G. destruct (Declarations.collect _ _) as [[ds hs]|] eqn:C;[|discriminate].
  cbn [demand] in G. destruct (functions _ _ _ _) as [ps|] eqn:F;[|discriminate].
  destruct (contracts hs ps) eqn:K;inversion G;subst.
  exists ts,ds,hs,fs. split;[exact R|]. split;[exact C|]. split;[exact F|].
  split;[exact K|]. split;[apply (checked_budgets depth source L)|].
  split;[unfold checkedProgram;now rewrite L|exact S].
Qed.

(* A unit of recognizer depth is one EBNF combinator, not a token.
   Use a source-dependent budget for the file and execution interfaces.
   The soundness theorem above is independent of this choice. *)
Definition inputBudget (s:string) := 64 * S (String.length s).
Definition checkFileDetailed (s:string) := inspect (inputBudget s) s.
Definition checkFile (s:string) := typeCheck (inputBudget s) s.
Theorem checkFile_sound s : checkFile s = true -> fileSafe (inputBudget s) s.
Proof. apply typecheck_sound. Qed.
