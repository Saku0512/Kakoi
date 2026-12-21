From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Inline.
Fixpoint parametersFor (ps : fields) xs :=
  match ps,xs with
  | [],[] => Some Nil
  | (_,t)::tail,a::more =>
    let? v := finalizeAt t a in let? rest := parametersFor tail more in Some (Arg (tree v) rest)
  | _,_ => None end.
Definition call ds fs env x args :=
  match local env x with
  | Some _ => None
  | None =>
    if String.eqb x "base" then match args with
    | [a] => if noVoid a then Some (payload a) else None | _ => None end
    else match lookup fs x with
    | Some h => let? es := parametersFor (formals h) args in
      Some (Expr (returns h) false (Invoke (numberOf h) es) None)
    | None => match args with
      | [a] => if String.eqb x "typeof" then typeofExpr a else
         if String.eqb x "rational" && integral (label a) then toRatio a else
         let? ty := typeOf ds x in finishAt true ty a
      | _ => None end end end.

Definition infixInfo s :=
  match s with
  | "||" => Some (1,Either) | "&&" => Some (2,Both)
  | "==" => Some (3,Rel Equal) | "!=" => Some (3,Rel Unequal)
  | "<" => Some (3,Rel Less) | "<=" => Some (3,Rel AtMost)
  | ">" => Some (3,Rel Greater) | ">=" => Some (3,Rel AtLeast)
  | "+" => Some (4,Math Add) | "-" => Some (4,Math Sub)
  | "*" => Some (5,Math Mul) | "/" => Some (5,Math Div) | "%" => Some (5,Math Rem)
  | _ => None end.
Fixpoint readArgs fuel (parse : reader expr) ts :=
  match fuel with
  | 0 => None
  | S n =>
    let? (a,rest) := parse ts in
    match rest with
    | Mark ")"::tail => Some ([a],tail)
    | Mark ","::tail =>
      let? (es,more) := readArgs n parse tail in Some (a::es,more)
    | _ => None end end.
Definition argsAfterOpen fuel parse ts :=
  match ts with Mark ")"::tail => Some ([],tail) | _ => readArgs fuel parse ts end.
Fixpoint many fuel (parse:reader expr) ts :=
  match fuel with
  | 0 => None
  | S k =>
    let? (a,r) := parse ts in
    match r with
    | Mark "]"::rest => Some ([a],rest)
    | Mark ","::more => let? (xs,rest) := many k parse more in Some (a::xs,rest)
    | _ => None end end.
Fixpoint entries fuel (parse:string -> reader expr) acc ts :=
  match fuel,ts with
  | S k,Name x::Mark ":"::more =>
    if absent acc x then let? (v,r) := parse x more in
      match r with
      | Mark "}"::tail => Some (rev ((x,v)::acc),tail)
      | Mark ","::tail => entries k parse ((x,v)::acc) tail
      | _ => None end else None
  | _,_ => None end.
Fixpoint aggregate fuel (parse:reader expr) dst ts : option (expr*tokens) :=
  match fuel with
  | 0 => None
  | S n =>
    let child := fun name xs =>
      match dst,xs with
      | Some d,Mark "["::_ | Some d,Mark "{"::_ | Some d,Mark "("::_ =>
        match lookup (children d) name with
        | Some u => match aggregate n parse (Some u) xs with
          | Some (v,Mark s::tail) => if existsb (String.eqb s) [",";"]";"}"]
            then Some (v,Mark s::tail) else parse xs
          | _ => parse xs end
        | _ => parse xs end
      | _,_ => parse xs end in
    match ts with
    | Mark "("::rest => let? (v,r) := aggregate n parse dst rest in
      let? tail := mark ")" r in Some (v,tail)
    | Mark "["::rest =>
      let? (args,r) := match rest with
        | Mark "]"::tail => Some ([],tail) | _ => many fuel (child "") rest end in
      let? a := arrayLiteral dst args in Some (a,r)
    | Mark "{"::rest =>
      let? (args,r) := match rest with
        | Mark "}"::tail => Some ([],tail) | _ => entries fuel child [] rest end in
      let? a := recordLiteral dst args in Some (a,r)
    | _ => None end end.
Definition nextSlot (env:scopes) :=
  fold_right (fun p k => Nat.max (S (index (snd p))) k) 0 (List.concat env).
Fixpoint typedArguments fuel (parse:reader expr) (ps:fields) ts :=
  match fuel,ps with
  | _,[] => let? r := mark ")" ts in Some ([],r)
  | S k,(_,dst)::tail =>
    let? (v,r) := match ts with
      | Mark "{"::_ | Mark "["::_ | Mark "("::_ =>
        match aggregate fuel parse (Some dst) ts with
        | Some (v,Mark s::rest) => if String.eqb s ")" || String.eqb s ","
          then Some (v,Mark s::rest) else parse ts
        | _ => parse ts end
      | _ => parse ts end in
    match tail with
    | [] => let? more := mark ")" r in Some ([v],more)
    | _ => let? more := mark "," r in let? (xs,suffix) := typedArguments k parse tail more in
           Some (v::xs,suffix) end
  | _,_ => None end.
Definition callArgs fuel ds fs x parse ts :=
  match lookup fs x with
  | Some h => typedArguments fuel parse (formals h) ts
  | None => match lookup ds x with
    | Some d => typedArguments fuel parse [("",d)] ts
    | _ => argsAfterOpen fuel parse ts end end.
Fixpoint oddsBlock fuel ds (parse:scopes -> reader expr) outer frame next bs ts : option (expr*tokens) :=
  match fuel with
  | 0 => None
  | S k =>
    let allowed := permittedIndex outer (nextSlot outer) next in
    let readAt := parse (frame::outer) in
    match ts with
    | Name "let"::Name x::rest =>
      let? (dst,r) := match rest with Mark ":"::more =>
        let? (d,tail) := readType ds more in Some (Some d,tail)
      | _ => Some (None,rest) end in
      let? rhs := mark "=" r in let? (a,more) := readAt rhs in let? tail := mark ";" more in
      let? v := match dst with Some d => finalizeAt d a | None => inferItem a end in
      if absent frame x && pureTerm allowed true (tree v) && nonTimed (limits (info (label v))) then
        oddsBlock k ds parse outer ((x,Local next (label v) false None)::frame)
          (S next) ((next,v)::bs) tail else None
    | _ =>
      let? (a,tail) := readAt ts in let? rest := mark "}" tail in
      if eqTy (kind (label a)) Boolean && pureTerm allowed true (tree a) then
        let? p := exactOdds outer (rev bs) (tree a) in Some (constantD (simple Fraction) (Ratio p),rest)
      else None end end.
Definition primary fuel ds fs env (parse : scopes -> nat -> reader expr) : reader expr := fun ts =>
  let readE := parse env in
  match ts with
  | Mark "("::rest => let? (a,more) := readE 1 rest in
    let? tail := mark ")" more in Some (a,tail)
  | Mark s::rest =>
    if String.eqb s "-" || String.eqb s "!" then let? (a,tail) := readE 6 rest in let? r := unaryExpr (String.eqb s "-") a in Some (r,tail)
    else if String.eqb s "?" then let? (t,tail) := readAtom ds rest in let? v := drawExpr t in Some (v,tail)
    else aggregate fuel (readE 1) None ts
  | Constant (Int n)::Mark "?"::rest =>
    let? (t,tail) := readAtom ds rest in let? v := counted n t in Some (v,tail)
  | Name "odds"::Mark "{"::rest =>
    oddsBlock fuel ds (pureCalls ds fs (fun g => parse g 1)) env [] (nextSlot env) [] rest
  | Name x::Mark "::"::Name m::rest =>
    let? d := typeOf ds x in let? a := metaValue d m in Some (a,rest)
  | Name x::Mark "("::rest =>
    let? (args,tail) := callArgs fuel ds fs x (readE 1) rest in
    let? r := call ds fs env x args in Some (r,tail)
  | Name "true"::tail => Some (constantD boolD (Truth true),tail)
  | Name "false"::tail => Some (constantD boolD (Truth false),tail)
  | Name x::tail => match local env x with Some v => Some (variable v,tail) | None =>
      match tail with Mark "."::Name y::rest =>
        let? d := lookup ds x in let? a := enumValue d y in Some (a,rest)
      | _ => None end end
  | Constant v::tail => let? e := literal v in Some (e,tail)
  | _ => aggregate fuel (readE 1) None ts end.
(* Guards only change the type of a subsequent read. localType remains the
   declared destination and every assignment discards the temporary hint. *)
Definition narrowed d t :=
  D (nominal d) (kind t) (Opt (extra (info t)) (pool (info t)) (variants (info d))
    (belowAct (info d)) (aboveAct (info d)) (limits (info d)) (identity (info d))) (children d).
Definition restrictLocal (env:scopes) x (f:desc->option desc) :=
  match local env x with
  | None => env
  | Some l =>
    let d := match hint l with Some t => t | None => localType l end in
    match f d with
    | None => env
    | Some t => map (map (fun p => let v := snd p in
        (fst p,if Nat.eqb (index l) (index v)
          then Bind (index v) (localType v) (mutable v) (fact v) (Some (narrowed d t))
          else v))) env end end.
Definition slice op z (p:Z*Z) :=
  let '(l,h) := p in
  match op with
  | Less => interval l (Z.min h (z-1))
  | AtMost => interval l (Z.min h z)
  | Greater => interval (Z.max l (z+1)) h
  | AtLeast => interval (Z.max l z) h
  | Equal => interZ [(l,h)] [(z,z)] | Unequal => diffZ [(l,h)] [(z,z)] end.
Definition complement op := match op with
  | Less => AtLeast | Greater => AtMost | AtLeast => Less | AtMost => Greater
  | Equal => Unequal | Unequal => Equal end.
Definition reversed op := match op with
  | Less => Greater | Greater => Less | AtLeast => AtMost | AtMost => AtLeast | _ => op end.
Definition comparisonFact (yes rev:bool) op z d :=
  match infixInfo op with
  | Some (_,Rel r) =>
    let c := if rev then reversed r else r in let c := if yes then c else complement c in
    match plainSpan d with
    | Some s => Some (simple (Finite (flat_map (slice c z) s)))
    | None => match c with
      | Equal => if integral d then Some (simple (Finite [(z,z)])) else None
      | _ => None end end
  | _ => None end.
Definition refineGuard ds env (yes:bool) ts :=
  match ts with
  | Name x::Name "in"::more =>
    match readType ds more with
    | Some (t,[]) => restrictLocal env x (fun d =>
       if yes then Some t else match plainSpan d,plainSpan t with
        | Some l,Some r => Some (simple (Finite (diffZ l r))) | _,_ => None end)
    | _ => env end
  | Name x::Mark op::rest =>
    match signed rest with Some (z,[]) => restrictLocal env x (comparisonFact yes false op z)
    | _ => env end
  | _ => match signed ts with
    | Some (z,[Mark op;Name x]) => restrictLocal env x (comparisonFact yes true op z)
    | _ => env end end.
(* Look ahead only across a direct candidate. Parsing the candidate still
   checks every delimiter and distinguishes a constructor or a selection. *)
Fixpoint balancedEnd depth (ts:tokens) :=
  match ts with
  | [] => None
  | Mark "["::r | Mark "("::r | Mark "{"::r => balancedEnd (S depth) r
  | Mark "]"::r | Mark ")"::r | Mark "}"::r =>
    match depth with 0 => Some r | S k => balancedEnd k r end
  | _::r => balancedEnd depth r end.
Fixpoint literalEnd (ts:tokens) :=
  match ts with
  | Mark "["::r | Mark "{"::r => balancedEnd 0 r
  | Mark "("::r => let? more := literalEnd r in mark ")" more
  | _ => None end.
Definition rawCandidate fuel ds (parse:reader expr) ts :=
  let? r := literalEnd ts in
  match r with
  | Name "in"::more =>
    let? (d,tail) := readType ds more in
    let read := fun t => let? (v,rest) := parse t in Some (payload v,rest) in
    let? (v,rest) := aggregate fuel read (Some (payloadDomain d)) ts in
    match rest with Name "in"::_ => let? b := membership v d in Some (b,tail)
    | _ => None end
  | _ => None end.
Fixpoint parseExpr fuel ds fs env minP ts : option (expr*tokens) :=
  match fuel with
  | 0 => None
  | S k =>
    let parse := parseExpr k ds fs in
    let? (lhs,r) := match literalEnd ts with
      | Some (Name "in"::_) => if minP <=? 3 then rawCandidate k ds (parse env 1) ts
                               else primary k ds fs env parse ts
      | _ => primary k ds fs env parse ts end in
    let fix loop n a xs :=
      match n,xs with
      | S m,Mark "."::Name f::more => let? b := fieldOf a f in loop m b more
      | S m,Mark "["::more => let? (i,r) := parse env 1 more in let? tail := mark "]" r in
        let? v := selectAt a i in loop m v tail
      | S m,Name "in"::more => if minP <=? 3 then
        let? (t,suffix) := readType ds more in
        let? b := membership a t in loop m b suffix else Some (a,xs)
      | S m,Mark s::more =>
        match infixInfo s with
        | Some (p,op) => if minP <=? p then
          let test := firstn (List.length ts - List.length xs) ts in
          let next := match op with Both => refineGuard ds env true test
            | Either => refineGuard ds env false test | _ => env end in
          let? (rhs,suffix) := parse next (S p) more in
          let? b := infix op a rhs in loop m b suffix
          else Some (a,xs)
        | _ => Some (a,xs) end
      | _,_ => Some (a,xs) end in
    loop k lhs r end.
Definition parseDestination dst parse ts :=
  match dst,ts with
  | Some d,Mark "["::_ | Some d,Mark "{"::_ | Some d,Mark "("::_ =>
    match aggregate (S (List.length ts)) parse (Some d) ts with
    | Some (v,Mark ";"::tail) => Some (v,Mark ";"::tail)
    | _ => parse ts end
  | _,_ => parse ts end.
