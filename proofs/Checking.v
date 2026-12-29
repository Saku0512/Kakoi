(* Kakoi v0.3.0 public checking modes. Fragment success never returns runnable
   code. The optional rank budget is a per-loop cardinality admission limit. *)
From Coq Require Import List String Bool ZArith Arith.
Require Import Kakoi Literals Lexing Runtime Values Scanning Escapes Located ModuleCheck Schema Verdicts
  SourceTypes Declarations Modules Permissions Diagnostics SourceLaws FailureLaws.
Require Recognition Grammar.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Inductive mode := Executable | Fragment.
Record features := Features { probability:bool; lifetimes:bool; transitions:bool }.
Definition allFeatures := Features true true true.
Definition core := Features false false false.
Definition disabled cfg prev t tail :=
  match t with
  | Name "odds" => negb (probability cfg)
  | Name "family" | Name "typeof" => negb (transitions cfg)
  | Mark "@" => negb (lifetimes cfg)
  | Name "die" => match prev,tail with
      | Some (Mark "=>"),Mark ";"::_ => negb (lifetimes cfg) | _,_ => false end
  | Name "evolve" => match prev,tail with
      | Some (Mark "=>"),Mark "("::_ => negb (transitions cfg) | _,_ => false end
  | _ => false end.
Fixpoint firstDisabled cfg prev ts : option tokens :=
  match ts with
  | [] => None
  | t::r => if disabled cfg prev t r then Some ts else firstDisabled cfg (Some t) r end.
Definition loopSize ds ts :=
  match ts with
  | Name "for"::Mark "("::Name _::Name "in"::r =>
    let? (t,_) := readType ds r in option_map count (enumSeries t)
  | _ => None end.
Fixpoint largeLoop ds limit ts : option (tokens*Z) :=
  match ts with
  | [] => None
  | _::r => match loopSize ds ts with
    | Some size => if (limit <? size)%Z then Some (ts,size) else largeLoop ds limit r
    | _ => largeLoop ds limit r end end.
Definition overBudget n ts limit :=
  match limit with
  | Some cap => let? (ds,_) := Declarations.collect n ts in
                option_map (fun p => (fst p,cap,snd p)) (largeLoop ds cap ts)
  | None => None end.
Definition eof s := (String.length s,String.length s).
Definition coordinatesOf s (ts:tokens) :=
  match coordinates s with
  | Some (_,xs) => if Nat.eqb (List.length ts) 0 then eof s
      else nth (List.length xs - List.length ts) xs (eof s)
  | _ => eof s end.
Fixpoint seek (matches:lexeme -> bool) ts :=
  match ts with [] => [] | t::r => if matches t then ts else seek matches r end.
Definition named x t := match t with Name y => String.eqb x y | _ => false end.
Definition marked x t := match t with Mark y => String.eqb x y | _ => false end.
Fixpoint functionStart x ts :=
  match ts with
  | [] => []
  | t::r => match t,r with
    | Name "fn",Name y::_ => if String.eqb x y then r else functionStart x r
    | _,_ => functionStart x r end end.
Definition bodyStart ts := tl (seek (marked "{") ts).
Fixpoint atStatement n ts :=
  match n with
  | O => ts
  | S k => match resumeStatement (S (List.length ts)) ts with
    | Some tail => atStatement k tail | _ => [] end end.
Definition lastBrace ts :=
  match blockTokens (seek (marked "{") ts) with
  | Some (_,suffix) => skipn (List.length ts - S (List.length suffix)) ts
  | _ => [] end.
Fixpoint declarationStart x ts :=
  match ts with
  | [] => []
  | t::r => match t,r with
    | Name "type",Name y::_ | Name "family",Name y::_ | Name "fn",Name y::_ =>
        if String.eqb x y then r else declarationStart x r
    | _,_ => declarationStart x r end end.
Fixpoint siteAt matches remaining ts :=
  match ts with
  | [] | Mark ";"::_ => []
  | t::r => if matches t && Nat.eqb (untilSemicolon r) remaining
            then ts else siteAt matches remaining r end.
Fixpoint follow path ts : tokens :=
  match path with
  | [] => ts
  | c::r =>
    let next := match c with
    | FunctionSite x => bodyStart (functionStart x ts)
    | StatementSite i => atStatement (Nat.pred i) ts
    | LocalSite x => let here := seek (named x) ts in
        match r with [] => here | _ => tl here end
    | NameSite x | CallSite x | FieldSite x => seek (named x) ts
    | NameAt x n | CallAt x n => match siteAt (named x) n ts with
        | [] => seek (named x) ts | p => p end
    | OperatorSite x n _ => match siteAt (marked x) n ts with
        | [] => seek (marked x) ts | p => p end
    | ClauseSite x offset _ => skipn (2 + offset) (declarationStart x ts)
    | GuardSite => tl (seek (marked "(") ts)
    | LoopSite | ThenSite => bodyStart ts
    | ElseSite => match r with
      | GuardSite::_ | ElseSite::_ => tl (seek (named "else") ts)
      | _ => bodyStart (seek (named "else") ts) end
    | OddsSite => seek (named "odds") ts
    | _ => ts end in follow r next end.
(* Locate the read that crosses a declared limit in a straight-line
   prefix. Count operations in the checked body, then select the matching
   source occurrence. Never consult a protected payload. *)
Fixpoint readDenial b : option (nat*Z) :=
  match b with
  | StoreIn i e k =>
      let c := fst (costFrom i k) in
      match find (fun r => match Runtime.kind r with
        | ReadLimit => (Z.of_nat (amount r) <? c)%Z | _ => false end) (activated e) with
      | Some r => Some (i,(c - Z.of_nat (amount r))%Z)
      | _ => readDenial k end
  | Discard _ k | OutputLine _ _ k => readDenial k
  | _ => None end.
Fixpoint occurrence x n ts :=
  match ts with
  | [] => []
  | t::r => if named x t then
      match n with 0 => ts | S k => occurrence x k r end else occurrence x n r end.
Fixpoint argumentDenial (ps:scope) b : option (nat*Z) :=
  match ps with
  | [] => None
  | (_,l)::r =>
    let i := index l in
    let c := fst (costFrom i b) in
    match find (fun q => match Runtime.kind q with
      | ReadLimit => (Z.of_nat (amount q) <? c)%Z | _ => false end) (limits (info (localType l))) with
    | Some q => Some (i,(c - Z.of_nat (amount q))%Z)
    | None => argumentDenial r b end end.
Definition violationAt (permission:bool) args (env:scopes) prefix a :=
  let old := emit prefix (Back 0) in
  let count := List.length (allocated a) in
  let stmt := emit a (Back 0) in
  if permission then
    let all := emit prefix stmt in
    match readDenial all with
    | Some p => Some p
    | None => argumentDenial args all end
  else
    let? unavailableSlots := vacancies count [] old in
    let? (_,l) := find (fun p =>
      let i := index (snd p) in
      existsb (Nat.eqb i) unavailableSlots && ((0 <? fst (costFrom i stmt))%Z ||
        match vacancies count [i] stmt with None => true | _ => false end)) (List.concat env) in
    let i := index l in Some (i,fst (costFrom i stmt)).
Fixpoint deniedAt permission args n ds hs out env prefix ts : tokens :=
  match n,ts with
  | S k,_::_ =>
    let walk := buildBlock k ds hs out 1 in
    match nextStatement n ds hs out walk env (allocated prefix) ts with
    | Rejected _ => []
    | Accepted (a,next,rest) =>
        let p := followed prefix a in
        match violationAt permission args env prefix a with
        | None => deniedAt permission args k ds hs out next p rest
        | Some (i,excess) =>
          match find (fun p => Nat.eqb i (index (snd p))) (List.concat env) with
          | Some (x,_) =>
            let reads := fst (costFrom i (emit a (Back 0))) in
            occurrence x (Z.to_nat (reads-excess)) ts
          | None => [] end end end
  | _,_ => [] end.
Definition deniedTarget permission ts :=
  let n := S (List.length ts) in
  match Declarations.collect n ts with
  | Some (ds,hs) =>
    let sites := map (fun p =>
      let h := snd p in
      deniedAt permission (parameterScope (formals h)) n ds hs (returns h) [parameterScope (formals h)]
        (empty (map (fun a => (kind (snd a),false)) (formals h)))
        (sourceBody h)) hs in
    match find (fun p => match snd p with [] => false | _ => true end)
                (List.combine (map fst hs) sites) with
    | Some (x,suffix) =>
      let body := bodyStart (functionStart x ts) in
      match lookup hs x with
      | Some h => skipn (List.length (sourceBody h) - List.length suffix) body
      | None => [] end
    | None => [] end
  | None => [] end.
(* Registration precedes type expansion. Keep the original token suffix
   to point to the later definition even when earlier uses precede it. *)
Fixpoint repeatedName n names ts : option (string*tokens) :=
  match n,ts with
  | S k,Name kw::Name x::sep::r =>
      if existsb (String.eqb x) names then Some (x,Name x::sep::r)
      else let? (_,tail) := splitDecl (String.eqb kw "fn") 0 r in
           repeatedName k (x::names) tail
  | _,_ => None end.
Fixpoint aliasLoop n ds start x :=
  match n with
  | O => false
  | S k => match lookup ds x with
    | Some a => match tag a,rhs a with
      | "type",[Name y;Mark ";"] => String.eqb start y || aliasLoop k ds start y
      | _,_ => false end
    | None => false end end.
(* A declaration pass may stop before there is a procedure environment.
   Keep resolved types for forward references and locate the failed clause
   on its original declaration rather than blaming a dependent use. *)
Definition clauseError x why offset count :=
  Issue why [ClauseSite x offset count] "" None None.
Definition typeFailure (decls:list (string*sourceDecl)) resolved a :=
  let x := spelling a in
  match tag a,rhs a with
  | "type",Name y::r =>
    if absent resolved x then
      match typeOf resolved y with
      | None => if absent decls y && negb (existsb (String.eqb y) ["array";"struct";"enum"])
                then Some (clauseError x UnknownType 0 1) else None
      | Some d =>
        match readType resolved (rhs a) with
        | Some (u,Mark "=>"::Name policy::tail) =>
            if existsb (String.eqb policy) ["wrap";"clamp";"bounce"] then
              match builtIn u policy with
              | None => Some (clauseError x InvalidPolicy
                            (List.length (rhs a) - S (List.length tail)) 1)
              | Some _ => None end
            else None
        | None => match r with
          | Mark "["::body => let? rest := balancedEnd 0 body in
            Some (clauseError x BadDeclaration 1 (List.length r - List.length rest))
          | _ => None end
        | _ => None end end
    else None
  | _,_ => None end.
Fixpoint partialTypes fuel defs fns ds :=
  match fuel with
  | 0 => ds
  | S k => let more := pass ds defs fns in
    if Nat.eqb (List.length ds) (List.length more) then ds else partialTypes k defs fns more end.
(* Retain the first definition of each name for diagnostic recovery.
   No recovered environment ever participates in successful checking. *)
Fixpoint registered n (acc:list (string*sourceDecl)) ts :=
  match n,ts with
  | S k,Name kw::Name x::_::r =>
      match splitDecl (String.eqb kw "fn") 0 r with
      | Some (body,tail) =>
          let id := if String.eqb x "main" then 0 else S (List.length acc) in
          let next := if absent acc x then (x,Raw id kw x body)::acc else acc in
          registered k next tail
      | None => rev acc end
  | _,_ => rev acc end.
Definition registrationFailures ts :=
  let n := S (List.length ts) in
  let decls := registered n [] ts in
  let '(fns,defs) := partition (fun d => String.eqb (tag d) "fn") (map snd decls) in
  let resolved := partialTypes (List.length defs) defs fns [] in
  let duplicates := match repeatedName n [] ts with
    | Some (x,_) => [Issue DuplicateBinding [NameSite x] "" None None]
    | None => [] end in
  let cycles := match find (fun p => aliasLoop (List.length decls) decls (fst p) (fst p)) decls with
    | Some (x,_) => [Issue DependencyCycle [NameSite x] "" None None]
    | None => [] end in
  duplicates ++ cycles ++ flat_map (fun a => match typeFailure decls resolved a with
    | Some d => [d] | None => [] end) defs.
Definition target ts d :=
  match cause d,sourcePath d with
  | MissingReturn,FunctionSite x::_ => lastBrace (functionStart x ts)
  | InvalidEntry,_ => declarationStart "main" ts
  | DuplicateBinding,[NameSite _] =>
    match repeatedName (S (List.length ts)) [] ts with Some (_,r) => r | None => [] end
  | DependencyCycle,[NameSite x] => declarationStart x ts
  | DeniedAccess,[] | DeniedAccess,[FunctionSite _] => deniedTarget true ts
  | InvalidFlow,[] => deniedTarget false ts
  | UnknownType,path =>
    match follow path ts with
    | Name _::Mark ":"::r | Mark "?"::r => r
    | r => r end
  | OwnershipConflict,path =>
      match follow path ts with Name x::r => seek (named x) r | _ => [] end
  | MissingEvidence,path | InvalidDomain,path =>
      let r := follow path ts in
      match path with
      | [] => []
      | _ => match rev path with
        | (CallSite _ | CallAt _ _)::_ => match seek (marked "::") r with
          | [] => r | suffix => skipn (List.length r - S (List.length suffix)) r end
        | _ => r end end
  | _,[] => []
  | _,path => follow path ts end.
(* Split only at delimiters of the enclosing argument list. Keep original
   token suffixes so nested calls and comments retain physical byte spans. *)
Fixpoint argumentEnd depth ts :=
  match ts with
  | [] => []
  | Mark "("::r | Mark "["::r | Mark "{"::r => argumentEnd (S depth) r
  | Mark ")"::r | Mark "]"::r | Mark "}"::r =>
      match depth with 0 => ts | S k => argumentEnd k r end
  | Mark ","::r => match depth with 0 => ts | _ => argumentEnd depth r end
  | _::r => argumentEnd depth r end.
Fixpoint argumentAt n ts :=
  match n with
  | 0 => ts
  | S k => match argumentEnd 0 ts with
    | Mark ","::r => argumentAt k r | _ => [] end end.
Definition spanOf s ts n :=
  let start := coordinatesOf s ts in
  match n with 0 | 1 => start
  | S k => (fst start,snd (coordinatesOf s (skipn k ts))) end.
Definition argumentSpan s ts i :=
  let a := argumentAt (Nat.pred i) (skipn 2 ts) in
  spanOf s a (List.length a - List.length (argumentEnd 0 a)).
Definition issueSpan s ts d :=
  let atSite := target ts d in
  match rev (sourcePath d),cause d with
  | ClauseSite _ _ n::_,_ => spanOf s atSite n
  | PrintSite i::_,_ => argumentSpan s atSite i
  | OperatorSite "[" _ _::_,InvalidIndex => coordinatesOf s atSite
  | (CallSite _ | CallAt _ _)::_,
      (ConstraintViolation | MissingEvidence | WrongType | InvalidCorrection) =>
      argumentSpan s atSite 1
  | _,_ => coordinatesOf s atSite end.
Inductive outcome :=
| Ready (fs:list proc)
| CheckedFragment
| Refused (d:diagnostic) (span:interval)
| Incomplete (why:reason) (span:interval) (limit required:option Z).
Definition publicCode r :=
  match r with
  | InvalidExpression | InvalidStatement | InvalidAggregate | BindingConflict => InvalidOperation
  | InvalidIndex => ConstraintViolation
  | InvalidFlow => InvalidState
  | _ => r end.
Definition codeIndex (r:reason) (p:nat) :=
  match r with
  | InvalidEncoding | SyntaxError | UnsupportedExtension | DuplicateBinding
  | WrongArity | InvalidState => 0
  | InvalidToken | InvalidEntry | NotMutable | OwnershipConflict => 1
  | UnknownType | WrongType | DeniedAccess => 2
  | UnknownName | InvalidOperation => 3
  | DependencyCycle | InvalidPolicy => 4
  | BadDeclaration | InvalidEffect | BadOdds => 5
  | ZeroDivisor => if Nat.eqb p 6 then 0 else 3
  | InvalidIndex => if Nat.eqb p 6 then 1 else 4
  | PredicateError => if Nat.eqb p 6 then 2 else 5
  | InvalidCorrection => if Nat.eqb p 6 then 3 else 6
  | InvalidDomain => 4
  | InvalidOrigin => 7
  | ConstraintViolation => if Nat.eqb p 6 then 6 else 8
  | MissingEvidence => if Nat.eqb p 6 then 7 else 9
  | MissingReturn => 10
  | _ => 0 end.
Definition diagnosticKey s ts d :=
  let p := priority d in
  let '(a,b) := issueSpan s ts d in
  let ranks := flat_map (fun site => match site with RankSite i => [i] | _ => [] end) (location d) in
  [Z.of_nat p; Z.of_nat a; Z.of_nat b] ++ ranks ++
    [(-1)%Z; Z.of_nat (codeIndex (publicCode (cause d)) p)].
Fixpoint keyLe (xs ys:list Z) :=
  match xs,ys with
  | [],_ => true | _,[] => false
  | x::xt,y::yt => if Z.eqb x y then keyLe xt yt else Z.ltb x y end.
Definition choose {A} (key:A -> list Z) a b :=
  if keyLe (key a) (key b) then a else b.
Definition selectIssue s ts e :=
  match Declarations.collect (inputBudget s) ts with
  | Some (ds,hs) =>
    let more := map (protect ts) (candidates (inputBudget s) ds hs) in
    fold_right (choose (diagnosticKey s ts)) e more
  | None => match registrationFailures ts with
    | [] => e
    | first::rest => fold_right (choose (diagnosticKey s ts)) first rest end end.
Definition report s ts fallback :=
  let d := selectIssue s ts fallback in
  let span := issueSpan s ts d in
  match cause d with
  | DepthLimit | ResourceLimit => Incomplete ResourceLimit span None None
  | r => Refused (Issue (publicCode r) (location d) (expectedName d)
                   (expectedSet d) (possibleSet d)) span end.
Definition fragmentOK fs :=
  unique (map ident fs) && forallb (fun f => checkBody fs f (start f) (code f)) fs.
Definition inspectFragment n ts : diagnosed unit :=
  match resolveDetailed n ts with
  | Rejected d => Rejected (protect ts d)
  | Accepted fs =>
    if fragmentOK fs then
      if forallb (fun f => budgetsOK (code f)) fs then Accepted tt else refusal DeniedAccess
    else refusal InvalidFlow end.
Definition classify n m s ts :=
  match m with
  | Executable => match inspect n s with
    | Accepted fs => Ready fs | Rejected d => report s ts d end
  | Fragment => match inspectFragment n ts with
    | Accepted _ => CheckedFragment | Rejected d => report s ts d end end.
(* A failed UTF-8 decode consumes only the valid prefix of the first
   invalid sequence, including a truncated prefix at end of input. *)
Definition invalidWidth (bs:list Z) :=
  match bs with
  | b::c::tail =>
    let second := if Z.eqb b 224 then between 160 191 c else
                  if Z.eqb b 237 then between 128 159 c else
                  if Z.eqb b 240 then between 144 191 c else
                  if Z.eqb b 244 then between 128 143 c else cont c in
    if between 224 244 b && second then
      match tail with d::_ => if between 240 244 b && cont d then 3 else 2
                    | [] => 2 end
    else 1
  | _ => 1 end.
Fixpoint badEncoding n pos bs :=
  match n with
  | 0 => (pos,pos)
  | S k => match decodeOne bs with
    | None => (pos,pos + invalidWidth bs)
    | Some (c,r) => badEncoding k (pos+width c) r end end.
(* The shortest remaining suffix across viable prefixes identifies the
   first token that cannot extend a parse. Continue past a sequence boundary
   only at endpoints returned by the same EBNF recognizer as recognizeFile. *)
Fixpoint remainingPrefix fuel pat (xs:Recognition.input) :=
  let size := List.length xs in
  match fuel with
  | 0 => size
  | S k =>
    let ends := fun a => Recognition.recognize Grammar.draft k a xs in
    let both := fun a b => fold_right Nat.min (remainingPrefix k a xs)
      (map (remainingPrefix k b) (ends a)) in
    match pat with
    | Recognition.Empty => size
    | Recognition.Terminal t =>
        match xs with
        | labels::tail => if in_dec string_dec t labels then List.length tail else size
        | [] => 0 end
    | Recognition.Link name => remainingPrefix k (Grammar.draft name) xs
    | Recognition.Either a b => Nat.min (remainingPrefix k a xs) (remainingPrefix k b xs)
    | Recognition.Then a b => both a b
    | Recognition.Many a => both a (Recognition.Many a)
    end end.
Definition syntaxSpan n s ts :=
  let leftOver := remainingPrefix n (Recognition.Link "program") (map terminals ts) in
  coordinatesOf s (skipn (List.length ts - leftOver) ts).
Definition check03 m cfg limit s :=
  let n := inputBudget s in
  match recognizeFile n s with
  | None => match scanFile s with
    | Some ts => Refused (blank SyntaxError) (syntaxSpan n s ts)
    | None => match scalars s with
      | Some cs => Refused (blank InvalidToken) (invalidTokenSpan s cs)
      | None => Refused (blank InvalidEncoding)
          (badEncoding (String.length s) 0 (bytes s)) end end
  | Some ts => match firstDisabled cfg None ts with
    | Some r => Refused (blank UnsupportedExtension) (coordinatesOf s r)
    | None => match overBudget n ts limit with
      | Some (r,cap,size) => Incomplete ResourceLimit (coordinatesOf s r) (Some cap) (Some size)
      | None => classify n m s ts end end end.
Definition checkProgram := check03 Executable allFeatures None.
Definition checkDeclarations := check03 Fragment allFeatures None.

Definition stableCode r :=
  match r with
  | ScanFailure => "InvalidToken"
  | SyntaxOrDepth _ => "SyntaxError"
  | DepthLimit => "ResourceLimit"
  | BadDeclaration => "InvalidDeclaration"
  | UnknownName => "UnknownName"
  | UnknownType => "UnknownType"
  | DuplicateBinding => "DuplicateBinding"
  | NotMutable => "NotMutable"
  | WrongType => "WrongType"
  | WrongArity => "WrongArity"
  | InvalidExpression => "InvalidExpression"
  | InvalidStatement => "InvalidStatement"
  | InvalidAggregate => "InvalidAggregate"
  | InvalidIndex => "InvalidIndex"
  | InvalidOperation => "InvalidOperation"
  | ZeroDivisor => "ZeroDivisor"
  | InvalidDomain => "InvalidDomain"
  | BadOdds => "InvalidOdds"
  | ConstraintViolation => "ConstraintViolation"
  | MissingEvidence => "MissingEvidence"
  | PredicateError => "PredicateError"
  | InvalidCorrection => "InvalidCorrection"
  | MissingReturn => "MissingReturn"
  | InvalidEntry => "InvalidEntry"
  | InvalidFlow => "InvalidFlow"
  | DeniedAccess => "DeniedAccess"
  | BindingConflict => "BindingConflict"
  | InvalidState => "InvalidState"
  | OwnershipConflict => "OwnershipConflict"
  | InvalidOrigin => "InvalidOrigin"
  | InvalidEffect => "InvalidEffect"
  | InvalidPolicy => "InvalidPolicy"
  | InvalidEncoding => "InvalidEncoding"
  | InvalidToken => "InvalidToken"
  | SyntaxError => "SyntaxError"
  | UnsupportedExtension => "UnsupportedExtension"
  | DependencyCycle => "DependencyCycle"
  | ResourceLimit => "ResourceLimit"
  end.
Definition positionText (span:interval) :=
  ("[" ++ decimalNat (fst span) ++ "," ++ decimalNat (snd span) ++ ")")%string.
Definition render03 r :=
  match r with
  | Ready _ => "Accepted"
  | CheckedFragment => "Accepted declaration fragment"
  | Refused d span => (stableCode (cause d) ++ " " ++ positionText span ++ " " ++ renderIssue d)%string
  | Incomplete c span cap size =>
    ("Incomplete " ++ stableCode c ++ " " ++ positionText span ++
      match cap,size with
      | Some n, Some k => (" loop ranks, limit " ++ Formatting.decimalText n ++ ", required " ++ Formatting.decimalText k)%string
      | _,_ => " elaboration depth" end)%string end.
