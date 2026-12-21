(* Register finite integer types and function signatures before resolving
   lexical addresses. A named type carries its identity independently of
   its admissible values and its boundary policy. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Notation "'let?' x ':=' a 'in' b" := (match a with Some x => b | None => None end)
  (at level 200, x pattern, a at level 100, b at level 200, right associativity).
Definition tokens := list lexeme.
Definition reader A := tokens -> option (A * tokens).
Definition lookup {A} (xs : list (string*A)) x :=
  option_map snd (find (fun p => String.eqb x (fst p)) xs).
Definition absent {A} (xs : list (string*A)) x :=
  match lookup xs x with None => true | _ => false end.
Definition mark s xs := match xs with
  | Mark a::rest => if String.eqb s a then Some rest else None
  | _ => None end.
Definition decimalRange lo hi :=
  if (lo <=? hi)%Z && (hi-lo <? 4096)%Z
  then Some (map (fun n => (lo+Z.of_nat n)%Z) (seq 0 (Z.to_nat (hi-lo+1)))) else None.
Definition rangeTokens : reader (Z*Z) := fun ts =>
  let? more := mark "[" ts in
  let? (a,tail) := signed more in
  match tail with
  | Mark "]"::rest => Some ((a,a),rest)
  | Mark ".."::xs => let? (b,ys) := signed xs in
    let? rest := mark "]" ys in Some ((a,b),rest)
  | _ => None end.
Record desc := Desc { nominal : string; kind : ty; policy : option (Z -> Z) }.
Definition simple t := Desc "" t None.
Definition intD := simple Integer.
Definition boolD := simple Boolean.
Definition unitD := simple Nothing.
Definition types := list (string*desc).
Definition typeOf (ds : types) x :=
  match x with
  | "int" => Some intD | "bool" => Some boolD | "string" => Some (simple Text)
  | _ => lookup ds x end.
Definition elements t := match kind t with Finite zs => Some zs | _ => None end.
Definition bounded lo hi action :=
  let? zs := decimalRange lo hi in Some (Desc "" (Finite zs) action).
Definition readType ds : reader desc := fun ts =>
  match ts with
  | Name "int"::Mark "["::rest =>
    let? ((a,b),tail) := rangeTokens (Mark "["::rest) in
    let? t := bounded a b None in Some (t,tail)
  | Name x::rest => let? t := typeOf ds x in Some (t,rest)
  | _ => None end.
Definition inclZ z xs := existsb (Z.eqb z) xs.
Definition setOp op xs ys :=
  match op with
  | "|" => Some (xs ++ filter (fun z => negb (inclZ z xs)) ys)
  | "&" => Some (filter (fun z => inclZ z ys) xs)
  | "DIFF" => Some (filter (fun z => negb (inclZ z ys)) xs)
  | _ => None end.
Definition setPrec op := match op with "|" => 1 | "&" | "DIFF" => 2 | _ => 0 end.
Fixpoint readSet fuel ds minP (ts : tokens) : option (list Z * tokens) :=
  match fuel with
  | 0 => None
  | S k =>
    let? (lhs,rest) :=
      match ts with
      | Mark "("::more => let? (s,r) := readSet k ds 1 more in
        let? after := mark ")" r in Some (s,after)
      | _ => let? (t,r) := readType ds ts in let? zs := elements t in
        match r with
        | Mark "["::_ => let? ((a,b),tail) := rangeTokens r in
          if (a <=? b)%Z then Some (filter (fun z => ((a <=? z) && (z <=? b))%Z) zs,tail)
          else None
        | _ => Some (zs,r) end end in
    let fix next left n xs :=
      match n,xs with
      | S m,Mark op::tail =>
        if minP <=? setPrec op then
          let? (rhs,suffix) := readSet k ds (S (setPrec op)) tail in
          let? combined := setOp op left rhs in next combined m suffix
        else Some (left,xs)
      | _,_ => Some (left,xs) end in
    next lhs k rest end.
Definition finiteDecl fuel ds name xs :=
  let? (zs,tail) := readSet fuel ds 1 xs in
  let? (mode,rest) := readPolicy tail in
  let? action :=
    match mode with
    | Source.Require => Some None
    | _ => match xs with
      | Name "int"::more =>
        let? ((lo,hi),r) := rangeTokens more in
        match r with
        | Mark "=>"::_ => match mode with
          | Source.Wrap => Some (Some (Intervals.wrap lo hi))
          | Source.Clamp => Some (Some (Intervals.clamp lo hi))
          | Source.Bounce => Some (Some (Intervals.bounce lo hi))
          | _ => None end
        | _ => None end
      | _ => None end end in
  Some (Desc name (Finite zs) action,rest).

(* Keep bodies as complete balanced blocks until all signatures exist. *)
Fixpoint matching (depth : nat) (xs : tokens) : option (tokens*tokens) :=
  match xs with
  | [] => None
  | t::tail =>
    let more := fun n => option_map (fun p => (t::fst p,snd p)) (matching n tail) in
    match t,depth with
    | Mark "}",0 => Some ([],tail)
    | Mark "}",S n => more n
    | Mark "{",_ => more (S depth)
    | _,_ => more depth end end.
Definition blockTokens ts := let? xs := mark "{" ts in matching 0 xs.
Definition fields := list (string*desc).
Fixpoint readParams fuel ds (acc : fields) ts :=
  match fuel,ts with
  | S n,Name x::Mark ":"::more =>
    if absent acc x then
      let? (t,rest) := readType ds more in
      let updated := (x,t)::acc in
      match rest with
      | Mark ")"::tail => Some (rev updated,tail)
      | Mark ","::tail => readParams n ds updated tail
      | _ => None end
    else None
  | _,_ => None end.
Record headerInfo := Header {
  numberOf : nat; formals : fields; returns : desc; sourceBody : tokens }.
Definition headers := list (string*headerInfo).
Definition readFunction fuel ds i xs :=
  let? (ps,r) := match xs with
    | Mark ")"::more => Some ([],more)
    | _ => readParams fuel ds [] xs end in
  let? (t,more) := match r with
    | Mark "->"::Name "void"::rest => Some (unitD,rest)
    | Mark "->"::rest => readType ds rest
    | _ => Some (unitD,r) end in
  let? (bs,tail) := blockTokens more in Some (Header i ps t bs,tail).
Fixpoint collect fuel (ds : types) (fs : headers) ts :=
  let fresh := fun x => negb (String.eqb x "print") && absent ds x && absent fs x in
  match fuel,ts with
  | _,[] => Some (ds,rev fs)
  | S k,Name "type"::Name x::Mark "="::more =>
    if fresh x then let? (t,rest) := finiteDecl k ds x more in collect k ((x,t)::ds) fs rest
    else None
  | S k,Name "fn"::Name x::Mark "("::more =>
    let i := if String.eqb x "main" then 0 else S (List.length fs) in
    if fresh x then let? (f,rest) := readFunction k ds i more in collect k ds ((x,f)::fs) rest
    else None
  | _,_ => None end.
