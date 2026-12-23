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
Record exits := Exits {
  trueExit : scopes; falseExit : scopes; splitCode : body -> body -> body }.
Record fragment := FlowResult {
  allocated : layout; falls : bool; emit : body -> body; outgoing : option scopes; splitExit : option exits }.
Definition BlockResult d f e o := FlowResult d f e o None.
Definition Frag d f e := BlockResult d f e None.
Definition finished env d := BlockResult d true (fun k => k) (Some env).
Definition afterBlock env f := match outgoing f with Some g => g | None => env end.
Definition closeBlock env f :=
  BlockResult (allocated f) (falls f) (emit f)
    (Some (tl (afterBlock ([]::env) f))).
Definition empty d := Frag d true (fun k => k).
Definition followed f g :=
  BlockResult (allocated g) (falls f && falls g) (fun k => emit f (emit g k)) (outgoing g).
Definition walker := scopes -> layout -> tokens -> diagnosed fragment.
Definition parameterScope (ps : fields) :=
  map (fun p => (fst (snd p), Bind (fst p) (snd (snd p)) false None None true))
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
(* Flow-dependent evidence follows immutable aliases without granting write access. *)
Definition boundLocal env i mut v :=
  Bind i (label v) mut (known v) None (mut || mutableRead env v).
Definition bindLocal env d x mut v :=
  match env with
  | [] => None
  | frame::outer =>
    if absent frame x && noVoid v then
      let i := List.length d in
      let l := boundLocal env i mut v in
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
  let! v := withFlow env a (match annotation with Some t => checkWrite false t a
    | _ => if mut && anonymous (label a) && integral (label a) && pending a then
          Accepted (payload a) else checkObservation a end) in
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
      | Some v =>
        let conflict := match install env i v (Back i) with
          | Relocate x _ _ | PassOwner x _ _ _ => Nat.eqb i x
          | _ => false end in
        if conflict then refusal OwnershipConflict else
        Accepted (Frag d true (install env i v),withFact env i (known v),after)
      | None =>
        let bounds := match op with
          | "+=" => plainSpan (inferred Add (variable l) a)
          | "-=" => plainSpan (inferred Sub (variable l) a)
          | _ => rangeOf candidate end in
        if mayInvalidate dest candidate bounds then
          Accepted (Frag d true (MayEnd i (raw candidate) (assignmentRule dest)),withFact env i None,after)
        else withFlow env candidate (Rejected (writeIssue dest candidate bounds)) end
  else refusal NotMutable.
Fixpoint printed env i xs :=
  match xs with
  | [] => Accepted Nil
  | a::tail =>
    let! v := withFlow env a (withinSite (PrintSite i)
      (if noVoid a then
         if eqTy (kind (label a)) Boolean then Accepted a else checkObservation a
       else refusal WrongType)) in
    let! rest := printed env (S i) tail in Accepted (Arg (tree v) rest) end.
Definition callStatement fuel ds fs parse env d x ts :=
  let! (args,r) := withinSite (CallSite x) (callArgs fuel ds fs x parse ts) in
  let! tail := requireMark ";" r in
  if String.eqb x "print" then
    match local env x with
    | Some _ => refusal BindingConflict
    | _ => let! es := printed env 1 args in
      Accepted (Frag d true (OutputLine (renderLine (map label args)) es),env,tail) end
  else let! v := call (CallSite x) ds fs env x args in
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
    let! v := withFlow env a (checkWrite false out a) in
    let code := match sourceOwner env (tree v) with
      | Some i => ReturnOwner i | None => ExitWith (tree v) end in
    Accepted (Frag d false (fun _ => code),tail) end.

(* A skipped block still has to resolve names and check closed writes.
   A nonconstant, compatible initializer in a dead arm supplies a type for
   the rest of the block but no runtime value or proof of membership. *)
Definition dormantBinding ds parse env d x mut ts :=
  let! (annotation,r) := match ts with
    | Mark ":"::more => let! (t,rest) := demand UnknownType (readType ds more) in Accepted (Some t,rest)
    | _ => Accepted (None,ts) end in
  let! rhs := requireMark "=" r in
  let! (a,tail) := parseDestination annotation parse rhs in
  let! after := requireMark ";" tail in
  match annotation,known a,env with
  | Some t,None,frame::outer =>
    if ordinaryMatch t a && noVoid a then
      if absent frame x then
        Accepted (((x,Local (List.length d) t mut None)::frame)::outer,d++[(kind t,true)],after)
      else refusal DuplicateBinding
    else refusal WrongType
  | _,_,_ =>
    let! (f,next,rest) := bindSource ds parse env d x mut ts in Accepted (next,allocated f,rest) end.
Fixpoint dormant fuel ds fs (walk:walker) pos env d ts : diagnosed fragment :=
  match fuel,ts with
  | S k,Name kw::Name x::r =>
      if String.eqb kw "let" || String.eqb kw "var" then
        let! (next,d',tail) := withinSite (StatementSite pos) (withinSite (LocalSite x)
          (dormantBinding ds (readExpression fuel ds fs env 1) env d x (String.eqb kw "var") r)) in
        dormant k ds fs walk (S pos) next d' tail
      else walk env d ts
  | _,_ => walk env d ts end.
Definition checkArm fuel ds fs walk reachable env d ts :=
  if reachable : bool then walk env d ts
  else let! _ := dormant fuel ds fs walk 1 (forgetFacts env) d ts in Accepted (finished env d).
(* Retain the union of integer facts at a join without changing the
   assignment type. Identify outer bindings by slot, even under shadowing. *)
Definition joinedFacts (env left right:scopes) :=
  let read := fun i g =>
    let? (_,l) := find (fun p => Nat.eqb i (index (snd p))) (List.concat g) in
    rangeOf (variable l) in
  map (map (fun p =>
    let l := snd p in let i := index l in let t := localType l in
    (fst p,if mutable l then
      match read i left,read i right,limits (info t) with
      | Some a,Some b,[] =>
        Bind i t true None (Some (narrowed t (simple (Finite (unionZ a b))))) true
      | _,_,_ => Local i t true None end
    else l))) env.
Fixpoint branchFacts n ds env yes ts :=
  match n,ts with
  | S k,Mark "!"::r => branchFacts k ds env (negb yes) r
  | S k,Mark "("::r =>
    match balancedEnd 0 r with
    | Some [] => branchFacts k ds env yes (firstn (Nat.pred (List.length r)) r)
    | _ => refineGuard ds env yes ts end
  | _,_ => refineGuard ds env yes ts end.
(* No later inference can inspect the old value through a spent read.
   The credit checker retains responsibility for static denial. *)
Definition afterReads (f:fragment) (env:scopes) :=
  map (map (fun p => let l := snd p in let t := localType l in
    (fst p,if existsb (fun r => match Runtime.kind r with
      | ReadLimit => true | _ => false end) (limits (info t)) then
      if (0 <? fst (costFrom (index l) (emit f (Back 0))))%Z
        then Local (index l) t (mutable l) None else l
    else l))) env.
Fixpoint conditional fuel ds fs (parse : reportReader expr) (walk : walker) env d ts
  : diagnosed (fragment*tokens)%type :=
  match fuel with
  | 0 => refusal DepthLimit
  | S k =>
    let! start := requireMark "(" ts in let! (guard,r) := withinSite GuardSite (parse start) in
    let! more := requireMark ")" r in
    if sameTy (kind (label guard)) Boolean then
      let! (yes,tail) := demand InvalidStatement (blockTokens more) in
      let test := firstn (List.length start - List.length r) start in
      let check := fun yes => checkArm fuel ds fs walk
        (match known guard with Some (Truth b) => Bool.eqb b yes | _ => true end) in
      let! y := withinSite ThenSite (check true ([]::branchFacts fuel ds env true test) d yes) in
      let! (n,after) :=
        match tail with
        | Name "else"::Name "if"::rest => withinSite ElseSite (conditional k ds fs parse walk env (allocated y) rest)
        | Name "else"::rest => let! (no,suffix) := demand InvalidStatement (blockTokens rest) in
          let! g := withinSite ElseSite (check false ([]::branchFacts fuel ds env false test) (allocated y) no) in Accepted (closeBlock env g,suffix)
        | _ => Accepted (finished (branchFacts fuel ds env false test) (allocated y),tail) end in
      let y := closeBlock env y in
      (* Both arms have been checked. Keep evaluation of the guard,
         including its reads, even when only one successor is possible. *)
      let chosen := fun arm =>
        BlockResult (allocated n) (falls arm)
          (fun c => Discard (tree guard) (emit arm c)) (outgoing arm) in
      let branch := match known guard with
        | Some (Truth b) => chosen (if b then y else n)
        | _ => FlowResult (allocated n) (falls y || falls n)
          (fun c => Cond (tree guard) (emit y c) (emit n c))
          (if negb (falls n) then outgoing y else
           if negb (falls y) then outgoing n else
             Some (joinedFacts env (afterBlock env y) (afterBlock env n)))
          (if falls y && falls n then Some (Exits (afterBlock env y) (afterBlock env n)
              (fun u v => Cond (tree guard) (emit y u) (emit n v))) else None) end in
      Accepted (branch,after)
    else withinSite GuardSite (refusal WrongType) end.

(* A back edge is permitted only for a reusable body. Track outer slots
   vacated by a transfer along normal exits. A replacement restores a slot.
   Returned paths do not enter a later rank. *)
Fixpoint vacancies (bound:nat) (xs:list nat) (b:body) : option (list nat) :=
  match b with
  | Back _ => Some xs
  | ReturnOwner x => if seen xs x then None else Some []
  | ExitWith _ => Some []
  | Relocate x i k | PassOwner x _ i k =>
      if seen xs x then None else
      vacancies bound (removeSlot i (if x <? bound then x::xs else xs)) k
  | EndLife x k | MayEnd x _ _ k =>
      if seen xs x then None else vacancies bound (if x <? bound then x::xs else xs) k
  | StoreIn i _ k => vacancies bound (removeSlot i xs) k
  | Cond _ y n =>
      let? a := vacancies bound xs y in
      let? c := vacancies bound xs n in Some (a++c)
  | Iterate _ _ _ _ k | Discard _ k | OutputLine _ _ k => vacancies bound xs k
  end.

(* Binary recursion over the actual cardinality. Stop on a rejected
   iteration or unconditional return, never on an expansion threshold. *)
Definition rankState := (fragment * list nat)%type.
Definition stepRank := Z -> rankState -> diagnosed rankState.
Definition advance (p:diagnosed rankState) (next:rankState -> diagnosed rankState) :=
  let! s := p in if falls (fst s) then next s else Accepted s.
Fixpoint ranks (run:stepRank) (n:positive) (j:Z) (s:rankState) : diagnosed rankState :=
  match n with
  | xH => run j s
  | xO m => advance (ranks run m j s) (ranks run m (j+Zpos m))
  | xI m => advance (ranks run m j s) (fun a =>
      advance (ranks run m (j+Zpos m) a) (run (j+2*Zpos m)%Z))
  end.
Definition forRank (walk:walker) env bound x t domain xs : stepRank :=
  fun j s =>
    let '(previous,missing) := s in
    let d := allocated previous in
    let i := List.length d in
    let v := atRank domain j in
    let incoming := afterBlock env previous in
    let inside := [(x,Local i t false (Some v))]::incoming in
    withinSite (RankSite j) (
      let! one := walk inside (d++[(kind t,true)]) xs in
      let! e := demand InvalidDomain (assertValue (kind t) v) in
      let! after :=
        match vacancies bound missing (emit one (Back i)) with
        | Some states => Accepted states
        | None =>
          match find (fun p => seen missing (index (snd p)) &&
            match vacancies bound [index (snd p)] (emit one (Back i)) with
            | Some _ => false | None => true end) (List.concat incoming) with
          | Some (name,_) => withinSite (NameSite name) (refusal InvalidState)
          | None => refusal InvalidState end end in
      let code := fun k => StoreIn i (addLimits (kind t) (limits (info t)) e) (emit one k) in
      Accepted (followed previous (BlockResult (allocated one) (falls one) code (outgoing (closeBlock incoming one))),after)).
Fixpoint writesOuter bound b :=
  match b with
  | Back _ | ReturnOwner _ | ExitWith _ => false
  | StoreIn i _ k | EndLife i k | MayEnd i _ _ k | Relocate _ i k | PassOwner _ _ i k =>
      (i <? bound) || writesOuter bound k
  | Cond _ y n | Iterate _ _ _ y n => writesOuter bound y || writesOuter bound n
  | Discard _ k | OutputLine _ _ k => writesOuter bound k end.
(* Closed form for the outgoing fact of a plain integer accumulator.
   Retain Iterate for execution, including every read and write. *)
Definition progression (lo n:Z) := (n * (2*lo+n-1) / 2)%Z.
Definition accumulateFacts env x t xs :=
  match xs,plainSpan t with
  | [Name dest;Mark op;Name y;Mark ";"],Some [(lo,hi)] =>
    let? l := local env dest in
    let d := localType l in
    match kind d,extra (info d),limits (info d),limits (info t) with
    | Integer,None,[],[] =>
      if String.eqb y x && negb (String.eqb dest x) &&
         (String.eqb op "+=" || String.eqb op "-=") && mutable l then
        let delta := progression lo (Spans.width (lo,hi)) in
        let v := match fact l with
          | Some (Int z) => Some (Int (if String.eqb op "+=" then z+delta else z-delta)%Z)
          | _ => None end in
        Some (withFact env (index l) v)
      else None
    | _,_,_,_ => None end
  | _,_ => None end.
Definition loopSource fuel ds fs (walk:walker) env (d:layout) ts :=
  match ts with
  | Mark "("::Name x::Name "in"::r =>
    let! (t,more) := demand UnknownType (readType ds r) in
    let! domain := domainCheck t (enumSeries t) in
    let! rest := requireMark ")" more in let! (xs,tail) := demand InvalidStatement (blockTokens rest) in
    let i := List.length d in
    let outer := forgetFacts env in
    let uniform := fun (_:unit) => walk ([(x,Local i t false None)]::outer) (d++[(kind t,true)]) xs in
    let expand := fun n =>
      let! (f,_) := ranks (forRank walk env i x t domain xs) n 0%Z (empty d,[]) in
      Accepted (f,afterBlock outer f,tail) in
    match count domain with
    | Z0 | Zneg _ => let! _ := dormant fuel ds fs walk 1 ([(x,Local i t false None)]::outer) (d++[(kind t,true)]) xs in Accepted (empty d,env,tail)
    | Zpos xH => expand xH
    | Zpos n =>
      match uniform tt with
      | Accepted one =>
        let b := emit one (Back i) in
        match falls one,vacancies i [] b with
        | true,Some [] =>
          let code := Frag (allocated one) true (Iterate i domain (limits (info t)) b) in
          if writesOuter i b then
            match accumulateFacts env x t xs with
            | Some after => Accepted (code,after,tail)
            | None => expand n end
          else Accepted (code,env,tail)
        | _,_ => expand n end
      | Rejected _ => expand n end end
  | _ => refusal InvalidStatement end.
Definition statementCode fuel ds fs out walk env d ts :=
  let parse := readExpression fuel ds fs env 1 in
  match ts with
  | Name "return"::r => let! (v,tail) := withinSite ReturnSite (returnSource env out parse d r) in
    let! _ := dormant fuel ds fs walk 2 (forgetFacts env) d tail in
    Accepted (v,env,[])
  | Name "if"::r => let! (v,tail) := conditional fuel ds fs parse walk env d r in Accepted (v,afterBlock (forgetFacts env) v,tail)
  | Name "for"::r => withinSite LoopSite (loopSource fuel ds fs walk env d r)
  | Name "let"::Name x::r => withinSite (LocalSite x) (bindSource ds parse env d x false r)
  | Name "var"::Name x::r => withinSite (LocalSite x) (bindSource ds parse env d x true r)
  | Name x::Mark "("::r => callStatement fuel ds fs parse env d x r
  | Name x::Mark op::r => withinSite (LocalSite x) (assignSource parse env d x op r)
  | _ => refusal InvalidStatement end.
Definition nextStatement fuel ds fs out walk env d ts :=
  let! (v,next,rest) := statementCode fuel ds fs out walk env d ts in
  Accepted (v,afterReads v next,rest).
(* At a failed proof over joined facts, retry the continuation on each
   predecessor. Emit two continuations only if both are certified. Each
   branch keeps its own layout and evaluation still takes a single arm. *)
Definition sameSites (a b:list contextPart) : {a=b}+{a<>b}.
Proof. decide equality. decide equality;auto using Nat.eq_dec,Z.eq_dec,string_dec,Bool.bool_dec. Defined.
Definition onAlternatives (walk:walker) current env suffix original : diagnosed fragment :=
  match cause original,splitExit current with
  | MissingEvidence,Some branches =>
    let start := allocated current in
    let arm := fun before d => walk (afterReads current before) d suffix in
    match arm (trueExit branches) start with
    | Accepted y =>
      match arm (falseExit branches) (allocated y) with
      | Accepted n =>
        let after := if negb (falls y) then outgoing n else if negb (falls n) then outgoing y else
          Some (joinedFacts env (afterBlock env y) (afterBlock env n)) in
        Accepted (BlockResult (allocated n) (falls y || falls n)
          (fun k => splitCode branches (emit y k) (emit n k)) after)
      | Rejected _ => Rejected original end
    | Rejected a =>
      match arm (falseExit branches) start with
      | Rejected b =>
        match cause a,cause b with
        | ConstraintViolation,ConstraintViolation =>
          if sameSites (location a) (location original) then
            if sameSites (location b) (location original) then
              let ranges := match possibleSet a,possibleSet b with
                | Some l,Some r => Some (unionZ l r) | _,_ => None end in
              Rejected (Issue ConstraintViolation (location original)
                         (expectedName original) (expectedSet original) ranges)
            else Rejected original
          else Rejected original
        | _,_ => Rejected original end
      | _ => Rejected original end end
  | _,_ => Rejected original end.
Fixpoint buildBlock fuel ds fs out pos env d ts : diagnosed fragment :=
  match ts,fuel with
  | [],_ => Accepted (finished env d)
  | _,0 => refusal DepthLimit
  | _,S n =>
    let walk := buildBlock n ds fs out 1 in
    let! (current,after,suffix) := withinSite (StatementSite pos) (nextStatement fuel ds fs out walk env d ts) in
    let next := buildBlock n ds fs out (S pos) in
    match next after (allocated current) suffix with
    | Accepted rest => Accepted (followed current rest)
    | Rejected e => onAlternatives next current after suffix e end end.
Definition inputsFunded h b :=
  forallb (fun p =>
    let l := snd p in forallb (within (costFrom (index l) b)) (limits (info (localType l))))
    (parameterScope (formals h)).
Definition functionOf fuel ds fs h :=
  let inputs := map (fun p => kind (snd p)) (formals h) in
  let result := kind (returns h) in
  let! block := buildBlock fuel ds fs (returns h) 1 [parameterScope (formals h)]
                    (map (fun t => (t,false)) inputs) (sourceBody h) in
  if (negb (falls block)) || (if sameTy result Nothing then true else false) then
    let body := emit block (ExitWith (Lit Nothing Unit)) in
    if inputsFunded h body then
      Accepted (ProcDef (numberOf h) inputs result (skipn (List.length inputs) (allocated block)) body)
    else refusal DeniedAccess
  else refusal MissingReturn.
Fixpoint functions fuel ds fs (hs : headers) :=
  match hs with
  | [] => Accepted []
  | (name,h)::tail => let! f := withinSite (FunctionSite name) (functionOf fuel ds fs h) in
      let! more := functions fuel ds fs tail in Accepted (f::more) end.
(* Replay independent statements after failure. No failed initializer
   supplies a value or layout slot. Suppress statements referring to such
   a binding until a fresh scope is checked. *)
Definition phase r :=
  match r with
  | ScanFailure | InvalidEncoding | InvalidToken => 1
  | SyntaxError | SyntaxOrDepth _ => 2
  | UnsupportedExtension => 3
  | DuplicateBinding | InvalidEntry | UnknownType | UnknownName
  | DependencyCycle | BadDeclaration => 4
  | WrongArity | NotMutable | WrongType | InvalidOperation | InvalidPolicy
  | InvalidEffect | InvalidExpression | InvalidStatement | InvalidAggregate | BindingConflict => 5
  | ZeroDivisor | InvalidIndex | PredicateError | InvalidCorrection
  | InvalidDomain | BadOdds | ConstraintViolation | MissingEvidence => 6
  | DepthLimit | ResourceLimit => 0
  | _ => 7 end.
Definition priority (e:diagnostic) :=
  match cause e with
  | ZeroDivisor | InvalidIndex | PredicateError | InvalidCorrection | ConstraintViolation | MissingEvidence =>
    if existsb (fun c => match c with FlowSite | RankSite _ | OperatorSite _ _ true => true | _ => false end) (location e)
    then 7 else phase (cause e)
  | r => phase r end.
Definition prefer (a b:diagnostic) := if priority a <=? priority b then a else b.
Fixpoint afterCompound fuel ts : option tokens :=
  match fuel,ts with
  | S k,Name _::Mark "("::body =>
      let? r := balancedEnd 0 body in let? (_,tail) := blockTokens r in
      match tail with
      | Name "else"::(Name "if"::_ as more) => afterCompound k more
      | Name "else"::r => option_map snd (blockTokens r)
      | _ => Some tail end
  | _,_ => None end.
Definition resumeStatement fuel ts :=
  match ts with
  | Name "if"::_ | Name "for"::_ => afterCompound fuel ts
  | _ => option_map snd (splitDecl false 0 ts) end.
Definition suppress ts blocked :=
  match ts with
  | Name "var"::Name x::_ | Name "let"::Name x::_ => x::blocked
  | _ => blocked end.
(* Replay only independent expression roots. Keep each original suffix for
   byte positions, and respect precedence so a failed operand never becomes
   a fictitious left operand of a lower-precedence operator. *)
Definition failedRead (parse:nat -> reportReader expr) prec r :=
  match parse prec r with Rejected e => [e] | _ => [] end.
Fixpoint siblingFailures (parse:nat -> reportReader expr) operand (ts:tokens) :=
  match ts with
  | [] | Mark ";"::_ | Mark "{"::_ => []
  | Mark ","::r => failedRead parse 1 r ++ siblingFailures parse false r
  | Mark s::r =>
      let next := match infixInfo s with
        | Some (p,_) => if operand then failedRead parse (S p) r else []
        | _ => [] end in
      next ++ siblingFailures parse (String.eqb s ")" || String.eqb s "]") r
  | _::r => siblingFailures parse true r end.
Fixpoint initializer ts :=
  match ts with
  | [] => []
  | Mark "="::r => r
  | _::r => initializer r end.
Definition independentReads parse ts :=
  match ts with
  | Name "let"::Name _::r | Name "var"::Name _::r =>
      siblingFailures parse false (initializer r)
  | Name "return"::r | Name "if"::Mark "("::r => siblingFailures parse false r
  | Name x::Mark "("::r => map (pushSite (CallSite x)) (siblingFailures parse false r)
  | Name _::Mark _::r => siblingFailures parse false r
  | _ => [] end.
(* A failed initializer registers a name but supplies no value. Suppress
   just the dependent lookup, not a whole statement mentioning that name. *)
Definition independent blocked e :=
  match cause e,rev (location e) with
  | UnknownName,(NameAt x _ | NameSite x | LocalSite x | CallSite x | CallAt x _)::_ =>
      negb (existsb (String.eqb x) blocked)
  | _,_ => true end.
Definition duplicateLocal (env:scopes) blocked ts :=
  match env,ts with
  | frame::_,Name "var"::Name x::_ | frame::_,Name "let"::Name x::_ =>
      if absent frame x && negb (existsb (String.eqb x) blocked) then []
      else [Issue DuplicateBinding [LocalSite x] "" None None]
  | _,_ => [] end.
Fixpoint collectFailures fuel ds hs out pos env d outer blocked ts : list diagnostic :=
  match fuel,ts with
  | S n,_::_ =>
    let walk := buildBlock n ds hs out 1 in
    map (pushSite (StatementSite pos)) (duplicateLocal env blocked ts) ++
    match nextStatement fuel ds hs out walk env d ts with
    | Accepted (a,next,rest) => collectFailures n ds hs out (S pos) next (allocated a) outer blocked rest
    | Rejected e =>
      let rest := match resumeStatement fuel ts with Some r => r | None => [] end in
      let here := firstn (List.length ts - List.length rest) ts in
      let later := collectFailures n ds hs out (S pos) env d outer (suppress ts blocked) rest in
      let siblings := independentReads (readExpression fuel ds hs env) here in
      let nested := match here with
      | Name "if"::Mark "("::start =>
        match balancedEnd 0 start with
        | Some rest => match blockTokens rest with
          | Some (yes,tail) =>
            let test := firstn (List.length start - S (List.length rest)) start in
            let branch := fun b part body =>
              map (pushSite part) (collectFailures n ds hs out 1
                ([]::refineGuard ds env b test) d (blocked ++ outer) [] body) in
            branch true ThenSite yes ++
            match tail with
            | Name "else"::r => match blockTokens r with
              | Some (no,_) => branch false ElseSite no | None => [] end
            | _ => [] end
          | _ => [] end
        | _ => [] end
      | _ => [] end in
      map (pushSite (StatementSite pos))
      (filter (independent (blocked ++ outer)) (e::siblings) ++ nested) ++ later
    end
  | _,_ => [] end.
Definition candidates fuel ds hs :=
  flat_map (fun p =>
    let h := snd p in
    map (pushSite (FunctionSite (fst p)))
      (collectFailures fuel ds hs (returns h) 1 [parameterScope (formals h)]
        (map (fun a => (kind (snd a),false)) (formals h)) [] [] (sourceBody h))) hs.
(* A replay with a joined environment can return a weaker answer at
   the very site already checked on both predecessors. Keep the refined
   finding and compare it only with independent alternatives. *)
Definition reconcile e d :=
  match cause e,cause d with
  | ConstraintViolation,MissingEvidence =>
      if sameSites (location e) (location d) then e else d
  | _,_ => d end.
Definition primaryFailure fuel ds hs e :=
  fold_right prefer e (map (reconcile e) (candidates fuel ds hs)).
Definition resolveDetailed fuel ts :=
  let! (ds,fs) := demand BadDeclaration (Declarations.collect fuel ts) in
  match functions fuel ds fs fs with
  | Rejected e => Rejected (primaryFailure fuel ds fs e)
  | Accepted ps => if contracts fs ps then Accepted ps else refusal DeniedAccess end.
Definition resolve fuel ts := projectResult (resolveDetailed fuel ts).
Definition hasRestrictions ts :=
  existsb (fun t => match t with Mark "@" => true | _ => false end) ts.
Definition protect ts err :=
  if hasRestrictions ts then
    Issue (cause err) (Verdicts.location err) (expectedName err) None None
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
  local next x = Some (boundLocal env (List.length d) mut v).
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
