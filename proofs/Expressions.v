From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Inline.
Require Import Permissions.
Definition mutableRead (env:scopes) a :=
  existsb (fun p => flowFact (snd p) && (0 <? readsAt (index (snd p)) (tree a))%Z)
          (List.concat env).
(* Record the evidence used by the failing check, separately from its
   source site. An unrelated mutable argument must not change its phase. *)
Definition withFlow {A} env a (result:diagnosed A) :=
  match result with
  | Rejected d => if mutableRead env a then Rejected (pushSite FlowSite d) else result
  | _ => result end.
Fixpoint parameterFlow env (ps:fields) xs d :=
  match ps,xs,location d with
  | (name,_)::tail,a::more,ParameterSite x::_ =>
      if String.eqb name x then withFlow env a (@Rejected actuals d)
      else parameterFlow env tail more d
  | _,_,_ => Rejected d end.
Fixpoint parametersFor (ps : fields) xs :=
  match ps,xs with
  | [],[] => Accepted Nil
  | (name,t)::tail,a::more =>
    let! v := withinSite (ParameterSite name) (checkWrite false t a) in
    let! rest := parametersFor tail more in Accepted (Arg (tree v) rest)
  | _,_ => refusal WrongArity end.
Definition call site ds fs env x args :=
  withinSite site
  (match local env x with
  | Some _ => refusal BindingConflict
  | None =>
    if String.eqb x "base" then match args with
    | [a] => if noVoid a then Accepted (payload a) else refusal WrongType
    | _ => refusal WrongArity end
    else match lookup fs x with
    | Some h => let! es := match parametersFor (formals h) args with
      | Accepted es => Accepted es
      | Rejected d => parameterFlow env (formals h) args d end in
      Accepted (Expr (returns h) false (Invoke (numberOf h) es) None)
    | None => match args with
      | [a] => if String.eqb x "typeof" then demand WrongType (typeofExpr a) else
         if String.eqb x "rational" && integral (label a) then demand WrongType (toRatio a) else
         let! ty := demand UnknownName (typeOf ds x) in withFlow env a (checkWrite true ty a)
      | _ => if String.eqb x "typeof" then refusal WrongArity else
          match typeOf ds x with Some _ => refusal WrongArity | None => refusal UnknownName end
      end end end).

Definition infixInfo s :=
  match s with
  | "||" => Some (1,Either) | "&&" => Some (2,Both)
  | "==" => Some (3,Rel Equal) | "!=" => Some (3,Rel Unequal)
  | "<" => Some (3,Rel Less) | "<=" => Some (3,Rel AtMost)
  | ">" => Some (3,Rel Greater) | ">=" => Some (3,Rel AtLeast)
  | "+" => Some (4,Math Add) | "-" => Some (4,Math Sub)
  | "*" => Some (5,Math Mul) | "/" => Some (5,Math Div) | "%" => Some (5,Math Rem)
  | _ => None end.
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
Fixpoint readArgs fuel (parse : reportReader expr) ts :=
  match fuel with
  | 0 => refusal DepthLimit
  | S n =>
    let! (a,rest) := parse ts in
    match rest with
    | Mark ")"::tail => Accepted ([a],tail)
    | Mark ","::tail =>
      let! (es,more) := readArgs n parse tail in Accepted (a::es,more)
    | _ => refusal InvalidAggregate end end.
Definition argsAfterOpen fuel parse ts :=
  match ts with Mark ")"::tail => Accepted ([],tail) | _ => readArgs fuel parse ts end.
Fixpoint many fuel (parse:reportReader expr) i ts :=
  match fuel with
  | 0 => refusal DepthLimit
  | S k =>
    let! (a,r) := withinSite (ElementSite i) (parse ts) in
    match r with
    | Mark "]"::rest => Accepted ([a],rest)
    | Mark ","::more => let! (xs,rest) := many k parse (S i) more in Accepted (a::xs,rest)
    | _ => refusal InvalidAggregate end end.
Fixpoint entries fuel (parse:string -> reportReader expr) acc ts :=
  match fuel,ts with
  | S k,Name x::Mark ":"::more =>
    if absent acc x then let! (v,r) := withinSite (FieldSite x) (parse x more) in
      match r with
      | Mark "}"::tail => Accepted (rev ((x,v)::acc),tail)
      | Mark ","::tail => entries k parse ((x,v)::acc) tail
      | _ => refusal InvalidAggregate end else refusal DuplicateBinding
  | _,_ => refusal InvalidAggregate end.
Fixpoint aggregate fuel (parse:reportReader expr) dst ts : diagnosed (expr*tokens)%type :=
  match fuel with
  | 0 => refusal DepthLimit
  | S n =>
    let child := fun name xs =>
      match dst, literalEnd xs with
      | Some d,Some (Mark s::_) =>
        match lookup (children d) name with
        | Some u => if existsb (String.eqb s) [",";"]";"}"]
            then aggregate n parse (Some u) xs else parse xs
        | _ => parse xs end
      | _,_ => parse xs end in
    match ts with
    | Mark "("::rest => let! (v,r) := aggregate n parse dst rest in
      let! tail := requireMark ")" r in Accepted (v,tail)
    | Mark "["::rest =>
      let! (args,r) := match rest with
        | Mark "]"::tail => Accepted ([],tail) | _ => many fuel (child "") 0 rest end in
      let! a := arrayLiteral dst args in Accepted (a,r)
    | Mark "{"::rest =>
      let! (args,r) := match rest with
        | Mark "}"::tail => Accepted ([],tail) | _ => entries fuel child [] rest end in
      let! a := recordLiteral dst args in Accepted (a,r)
    | _ => refusal InvalidAggregate end end.
Definition nextSlot (env:scopes) :=
  fold_right (fun p k => Nat.max (S (index (snd p))) k) 0 (List.concat env).
Definition contextual fuel (parse:reportReader expr) dst endings ts :=
  match literalEnd ts with
  | Some (Mark s::_) => if existsb (String.eqb s) endings then
      aggregate fuel parse (Some dst) ts else parse ts
  | _ => parse ts end.
Fixpoint typedArguments fuel (parse:reportReader expr) (ps:fields) ts :=
  match fuel,ps with
  | _,[] => let! r := demand WrongArity (mark ")" ts) in Accepted ([],r)
  | S k,(name,dst)::tail =>
    match ts with
    | Mark ")"::_ => refusal WrongArity
    | _ =>
    let! (v,r) := withinSite (ParameterSite name) (contextual fuel parse dst [")";","] ts) in
    match tail with
    | [] => let! more := demand WrongArity (mark ")" r) in Accepted ([v],more)
    | _ => let! more := demand WrongArity (mark "," r) in
           let! (xs,suffix) := typedArguments k parse tail more in Accepted (v::xs,suffix) end end
  | _,_ => refusal DepthLimit end.
Definition callArgs fuel ds fs x parse ts :=
  match lookup fs x with
  | Some h => typedArguments fuel parse (formals h) ts
  | None => match lookup ds x with
    | Some d => typedArguments fuel parse [("",d)] ts
    | _ => argsAfterOpen fuel parse ts end end.
Fixpoint oddsBlock fuel ds (parse:scopes -> reportReader expr) outer frame next bs ts : diagnosed (expr*tokens)%type :=
  match fuel with
  | 0 => refusal DepthLimit
  | S k =>
    let allowed := permittedIndex outer (nextSlot outer) next in
    let readAt := parse (frame::outer) in
    match ts with
    | Name "let"::Name x::rest =>
      let! (dst,r) := match rest with Mark ":"::more =>
        let! (d,tail) := demand UnknownType (readType ds more) in Accepted (Some d,tail)
      | _ => Accepted (None,rest) end in
      let! rhs := requireMark "=" r in let! (a,more) := withinSite (LocalSite x) (readAt rhs) in let! tail := requireMark ";" more in
      let! v := withinSite (LocalSite x) (match dst with Some d => checkWrite false d a | None => demand BadOdds (inferItem a) end) in
      if absent frame x && pureTerm allowed true (tree v) && nonTimed (limits (info (label v))) then
        oddsBlock k ds parse outer ((x,Local next (label v) false None)::frame)
          (S next) ((next,v)::bs) tail else refusal BadOdds
    | _ =>
      let! (a,tail) := readAt ts in let! rest := requireMark "}" tail in
      if eqTy (kind (label a)) Boolean && pureTerm allowed true (tree a) then
        let! p := demand BadOdds (exactOdds outer (rev bs) (tree a)) in Accepted (constantD (simple Fraction) (Ratio p),rest)
      else refusal BadOdds end end.
(* Record a position relative to the statement terminator. Sibling
   recovery may parse a shorter prefix, but retains the same tail. *)
Fixpoint untilSemicolon (ts:tokens) :=
  match ts with [] | Mark ";"::_ => 0 | _::r => S (untilSemicolon r) end.
Definition primary fuel ds fs env (parse : scopes -> nat -> reportReader expr) : reportReader expr := fun ts =>
  let readE := parse env in
  match ts with
  | Mark "("::rest => let! (a,more) := readE 1 rest in
    let! tail := requireMark ")" more in Accepted (a,tail)
  | Mark s::rest =>
    if String.eqb s "-" || String.eqb s "!" then let! (a,tail) := readE 6 rest in let! r :=
      withinSite (OperatorSite s (untilSemicolon rest) (mutableRead env a))
        (demand InvalidOperation (unaryExpr (String.eqb s "-") a)) in Accepted (r,tail)
    else if String.eqb s "?" then let! (t,tail) := demand UnknownType (readAtom ds rest) in
      let! v := withinSite (OperatorSite "?" (untilSemicolon rest) false) (domainCheck t (drawExpr t)) in
      Accepted (v,tail)
    else aggregate fuel (readE 1) None ts
  | Constant (Int n)::Mark "?"::rest =>
    let! (t,tail) := demand UnknownType (readAtom ds rest) in
    let! v := withinSite (OperatorSite "?" (untilSemicolon rest) false) (domainCheck t (counted n t)) in
    Accepted (v,tail)
  | Name "odds"::Mark "{"::rest =>
    let pure := fun g ts => let! (a,r) := parse g 1 ts in
      let expand := unfoldHelper (List.length fs) ds fs (fun h xs => projectResult (parse h 1 xs)) in
      let! e := demand BadOdds (inline expand (fun i => Some (Get i)) (tree a)) in
      Accepted (Expr (label a) (pending a) e (known a),r) in
    withinSite OddsSite (oddsBlock fuel ds pure env [] (nextSlot env) [] rest)
  | Name x::Mark "::"::Name m::rest =>
    let! d := demand UnknownType (typeOf ds x) in let! a := domainCheck d (metaValue d m) in Accepted (a,rest)
  | Name x::Mark "("::rest =>
    let site := CallAt x (S (untilSemicolon rest)) in
    let! (args,tail) := withinSite site (callArgs fuel ds fs x (readE 1) rest) in
    let! r := call site ds fs env x args in Accepted (r,tail)
  | Name "true"::tail => Accepted (constantD boolD (Truth true),tail)
  | Name "false"::tail => Accepted (constantD boolD (Truth false),tail)
  | Name x::tail => match local env x with Some v => Accepted (variable v,tail) | None =>
      match tail with Mark "."::Name y::rest =>
        let! d := demand UnknownName (lookup ds x) in let! a := demand UnknownName (enumValue d y) in Accepted (a,rest)
      | _ => withinSite (NameAt x (untilSemicolon tail))
          (refusal (match typeOf ds x, lookup fs x with
            | None,None => UnknownName | _,_ => InvalidOperation end)) end end
  | Constant v::tail => let! e := demand InvalidExpression (literal v) in Accepted (e,tail)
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
          then Bind (index v) (localType v) (mutable v) (fact v) (Some (narrowed d t)) (flowFact v)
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
Definition checkedInfix op a b :=
  let why := match merge (label a) (label b) with
    | None => WrongType
    | Some _ => if eqTy (kind (label (payload a))) (kind (label (payload b))) then
      match op with
      | Math ar => if zeroDivisor ar b then ZeroDivisor else InvalidOperation
      | _ => InvalidOperation end
      else InvalidOperation end in
  demand why (infix op a b).
Definition rawCandidate fuel ds (parse:reportReader expr) ts :=
  let! r := demand InvalidExpression (literalEnd ts) in
  match r with
  | Name "in"::more =>
    let! (d,tail) := demand UnknownType (readType ds more) in
    let read := fun t => let! (v,rest) := parse t in Accepted (payload v,rest) in
    let! (v,rest) := aggregate fuel read (Some (payloadDomain d)) ts in
    match rest with Name "in"::_ => let! b := demand WrongType (membership v d) in Accepted (b,tail)
    | _ => refusal InvalidExpression end
  | _ => refusal InvalidExpression end.
Fixpoint readExpression fuel ds fs env minP ts : diagnosed (expr*tokens)%type :=
  match fuel with
  | 0 => refusal DepthLimit
  | S k =>
    let parse := readExpression k ds fs in
    let! (lhs,r) := match literalEnd ts with
      | Some (Name "in"::_) => if minP <=? 3 then rawCandidate k ds (parse env 1) ts
                               else primary k ds fs env parse ts
      | _ => primary k ds fs env parse ts end in
    let fix loop n a xs :=
      match n,xs with
      | S m,Mark "."::Name f::more => let! b := demand InvalidAggregate (fieldOf a f) in loop m b more
      | S m,Mark "["::more => let! (i,r) := parse env 1 more in let! tail := requireMark "]" r in
        let! v := demand InvalidIndex (selectAt a i) in loop m v tail
      | S m,Name "in"::more => if minP <=? 3 then
        let! (t,suffix) := demand UnknownType (readType ds more) in
        let! b := demand WrongType (membership a t) in loop m b suffix else Accepted (a,xs)
      | S m,Mark s::more =>
        match infixInfo s with
        | Some (p,op) => if minP <=? p then
          let test := firstn (List.length ts - List.length xs) ts in
          let next := match op with Both => refineGuard ds env true test
            | Either => refineGuard ds env false test | _ => env end in
          let! (rhs,suffix) := parse next (S p) more in
          match checkedInfix op a rhs with
          | Accepted b => loop m b suffix
          | Rejected d => Rejected (pushSite
              (OperatorSite s (untilSemicolon more) (mutableRead env a || mutableRead env rhs)) d)
          end
          else Accepted (a,xs)
        | _ => Accepted (a,xs) end
      | _,_ => Accepted (a,xs) end in
    loop k lhs r end.
Definition parseExpr fuel ds fs env minP ts :=
  projectResult (readExpression fuel ds fs env minP ts).
Definition parseDestination dst (parse:reportReader expr) ts :=
  match dst with
  | Some d => contextual (S (List.length ts)) parse d [";"] ts
  | None => parse ts end.
