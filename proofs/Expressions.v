(* Precedence climbing and name resolution. Pending integer arithmetic
   keeps its nominal identity until the next destination or observation. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck SourceTypes.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Record expr := Expr { label : desc; pending : bool; tree : term; known : option datum }.
Record binding := Local { index : nat; localType : desc; mutable : bool; fact : option datum }.
Definition scope := list (string*binding).
Definition scopes := list scope.
Fixpoint local (env : scopes) x :=
  match env with [] => None | frame::outer =>
    match lookup frame x with None => local outer x | r => r end end.
Definition variable v := Expr (localType v) false (Get (index v)) (fact v).
Definition constantD t v := Expr t false (Lit (kind t) v) (Some v).
Definition literal v :=
  match v with
  | Int _ => Some (constantD intD v)
  | Truth _ => Some (constantD boolD v)
  | Str _ => Some (constantD (simple Text) v)
  | _ => None end.
Definition integral d := match kind d with Integer | Finite _ => true | _ => false end.
Definition raw a :=
  match kind (label a) with Finite _ => Forget (tree a) | _ => tree a end.
Definition anonymous t := String.eqb (nominal t) "".
Definition merge x y :=
  if anonymous x then Some y else
  if anonymous y || String.eqb (nominal x) (nominal y) then Some x else None.
Definition finalizeAt dst a :=
  let src := label a in
  if anonymous src || String.eqb (nominal src) (nominal dst) then
    match kind dst with
    | Finite zs =>
      if integral src then
        if (if sameTy (kind src) (kind dst) then negb (pending a) else false) then
          Some (Expr dst false (tree a) (known a))
        else match policy dst with
        | Some f => Some (Expr dst false (Correct zs f (raw a))
            (match known a with
             | Some (Int z) => Some (Int (if inclZ z zs then z else f z))
             | _ => None end))
        | None => match known a with
          | Some (Int z) => if inclZ z zs then Some (constantD dst (Int z)) else None
          | _ => None end end
      else None
    | Integer => if integral src then Some (Expr intD false (raw a) (known a)) else None
    | _ => if sameTy (kind src) (kind dst) then Some a else None end
  else None.
Definition observe a := finalizeAt (label a) a.
Definition noVoid a := match kind (label a) with Nothing => false | _ => true end.
Definition payload a := if integral (label a)
  then Expr intD false (raw a) (known a) else a.
Definition unaryExpr (negate : bool) a :=
  if negate then
    if integral (label a) then
      Some (Expr (label a) true (Negate (raw a))
        (match known a with Some (Int z) => Some (Int (-z)) | _ => None end))
    else None
  else match kind (label a) with
    | Boolean => Some (Expr boolD false (Invert (tree a))
         (match known a with Some (Truth b) => Some (Truth (negb b)) | _ => None end))
    | _ => None end.
Definition toPair op :=
  match op with Math a => Some (NumOp a) | Rel a => Some (Compare a) | _ => None end.
Definition fold op x y :=
  match known x,known y with
  | Some a,Some b =>
    match toPair op with
    | Some p => match pairEval p a b with ok v => Some v | _ => None end
    | None => match a,b with Truth u,Truth v =>
        Some (Truth (match op with Both => u && v | _ => u || v end))
      | _,_ => None end end
  | _,_ => None end.
Definition zeroDivisor op y :=
  match op,known y with Math Div,Some (Int 0) | Math Rem,Some (Int 0) => true | _,_ => false end.
Definition infix op x y :=
  let? dst := merge (label x) (label y) in
  if zeroDivisor op y then None else
  let a := payload x in let b := payload y in
  let? t := binTy op (kind (label a)) (kind (label b)) in
  Some (Expr (match t with Integer => dst | _ => boolD end)
    (match t with Integer => true | _ => false end)
    (Bin op (tree a) (tree b)) (fold op x y)).
Definition membership a t :=
  let? zs := elements t in
  if integral (label a) then Some (Expr boolD false (Belongs zs (raw a))
    (option_map (fun v => Truth (containsZ zs v)) (known a))) else None.
Fixpoint argumentsOf xs :=
  match xs with [] => Nil | a::rest => Arg (tree a) (argumentsOf rest) end.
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
      | [a] => let? ty := typeOf ds x in finalizeAt ty a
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
Definition primary fuel ds fs env (parse : nat -> reader expr) : reader expr := fun ts =>
  match ts with
  | Mark "("::rest => let? (a,more) := parse 1 rest in
    let? tail := mark ")" more in Some (a,tail)
  | Mark ("-" as s)::rest | Mark ("!" as s)::rest =>
    let? (a,tail) := parse 6 rest in let? r := unaryExpr (String.eqb s "-") a in Some (r,tail)
  | Mark "?"::rest =>
    let? (t,tail) := readType ds rest in let? zs := elements t in
    match zs with [] => None | _ => Some (Expr t false (Pick zs) None,tail) end
  | Name x::Mark "("::rest =>
    let? (args,tail) := argsAfterOpen fuel (parse 1) rest in
    let? r := call ds fs env x args in Some (r,tail)
  | Name "true"::tail => Some (constantD boolD (Truth true),tail)
  | Name "false"::tail => Some (constantD boolD (Truth false),tail)
  | Name x::tail => let? v := local env x in Some (variable v,tail)
  | Constant v::tail => let? e := literal v in Some (e,tail)
  | _ => None end.
Fixpoint parseExpr fuel ds fs env minP ts : option (expr*tokens) :=
  match fuel with
  | 0 => None
  | S k =>
    let parse := parseExpr k ds fs env in
    let? (lhs,r) := primary k ds fs env parse ts in
    let fix loop n a xs :=
      match n,xs with
      | S m,Name "in"::more => if minP <=? 3 then
        let? (t,suffix) := readType ds more in
        let? b := membership a t in loop m b suffix else Some (a,xs)
      | S m,Mark s::more =>
        match infixInfo s with
        | Some (p,op) => if minP <=? p then
          let? (rhs,suffix) := parse (S p) more in
          let? b := infix op a rhs in loop m b suffix
          else Some (a,xs)
        | _ => Some (a,xs) end
      | _,_ => Some (a,xs) end in
    loop k lhs r end.
