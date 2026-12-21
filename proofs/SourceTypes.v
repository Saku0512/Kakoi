From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Schema. Require Refinements.
Fixpoint containsText pat xs :=
  prefix pat xs || match xs with [] => false | _::tail => containsText pat tail end.
Definition countOK s := forallb (fun v => match v with
  | Some (Int n) => (0 <=? n)%Z | None => true | _ => false end) [low s;high s].
Definition countTest (bytes:bool) s v :=
  let f := fun n => inRange s (Int (Z.of_nat n)) in
  match v with
  | Array xs => f (List.length xs)
  | Str xs => f (if bytes then Refinements.utf8length xs else List.length xs)
  | _ => false end.
Definition strOnly (p:list nat->bool) v := match v with Str cs => p cs | _ => false end.
Definition arrOnly (p:list datum->bool) v := match v with Array xs => p xs | _ => false end.
Definition filterRule := (string * (datum -> bool) * option spanSpec * option desc)%type.
Definition condition (parse:reader desc) t k xs : option (filterRule*tokens) :=
  let basic := fun p r => Some ((k,p,None,None),r) in
  match k,t,xs with
  | "len",Text,_ | "len",Vector _,_ | "bytes",Text,_ =>
    let? (s,tail) := oneRange Integer true xs in
    if countOK s then Some ((k,countTest (String.eqb k "bytes") s,
      if String.eqb k "len" then Some s else None,None),tail) else None
  | "chars",Text,_ => let? (d,r) := parse xs in
    if eqTy (kind d) Character then
      Some ((k,strOnly (forallb (fun c => admits d (Rune c))),None,Some d),r) else None
  | "pattern",Text,Reg re::r => basic (strOnly (Pattern.matches re)) r
  | "prefix",Text,Constant (Str pat)::r => basic (strOnly (prefix pat)) r
  | "suffix",Text,Constant (Str pat)::r => basic (strOnly (fun s => prefix (rev pat) (rev s))) r
  | "contains",Text,Constant (Str pat)::r => basic (strOnly (containsText pat)) r
  | "lex",Text,_ => let? (s,tail) := oneRange Text true xs in basic (inRange s) tail
  | "unique",Vector u,Name b::r =>
    if String.eqb b "false" then basic (fun _ => true) r
    else if comparable false u then basic (arrOnly (distinctValues u)) r else None
  | "sorted",Vector u,Name b::r =>
    if comparable true u then basic (arrOnly (sortedValues u
      (if String.eqb b "asc" then AtMost else AtLeast))) r else None
  | _,_,_ => None end.
Fixpoint conditions fuel parse t seen ts :=
  match fuel,ts with
  | S n,Name key::Mark ":"::xs =>
    if existsb (String.eqb key) seen then None else
    let? (f,r) := condition parse t key xs in
    match r with
    | Mark "]"::tail => Some ([f],tail)
    | Mark ","::tail => let? (fs,more) := conditions n parse t (key::seen) tail in Some (f::fs,more)
    | _ => None end
  | _,_ => None end.
Fixpoint product {A:Type} (xs:list A) n :=
  match n with 0 => [[]] | S k =>
    let rest := product xs k in flat_map (fun a => map (cons a) rest) xs end.
Definition wordsOf d (fs:list filterRule) : option supply :=
  let? (_,len,_) := find (fun f => String.eqb (fst (fst (fst f))) "len") fs in
  let? s := len in
  let? lens := intSpan Integer (match low s with
    | None => Span (Some (Int 0)) (high s) true true 1 | _ => s end) in
  let? el := match kind d with
    | Text => let? f := find (fun f => String.eqb (fst (fst (fst f))) "chars") fs in snd f
    | _ => lookup (children d) "" end in
  let? alphabet := finitePool el in
  Some (fun u => let xs := alphabet u in
    flat_map (fun n => map (fun vs => match kind d with
      | Text => Str (map (fun v => match v with Rune c => c | _ => 0 end) vs)
      | _ => Array vs end) (product xs (Z.to_nat n))) (expandZ lens)).
Definition constraintOf fuel parse d ts :=
  match ts with
  | Mark "["::Name _::Mark ":"::_ =>
    let? (fs,r) := conditions fuel parse (kind d) [] (List.tl ts) in
    Some (restrict d (fun v => Some (forallb (fun f => snd (fst (fst f)) v) fs))
           (match wordsOf d fs with Some f => Some f | _ => finitePool d end),r)
  | Mark ("[" as s)::xs | Mark ("(" as s)::xs =>
    let? (alts,r) := alternatives fuel (eraseWidth (kind d)) (String.eqb s "[") xs in
    Some (constrain d alts,r)
  | _ => Some (d,ts) end.
Fixpoint readFields fuel (parse:reader desc) stop sep (acc:types) ts :=
  match fuel,ts with
  | S n,Name x::Mark ":"::more =>
    if absent acc x then
      let? (t,rest) := parse more in let updated := (x,t)::acc in
      match rest with
      | Mark s::tail =>
        if String.eqb stop s && String.eqb sep "," then Some (rev updated,tail) else
        if String.eqb s sep then readFields n parse stop sep updated tail else None
      | _ => None end else None
  | _,Mark s::tail => if String.eqb stop s && (String.eqb sep ";" ||
      (match acc with [] => true | _ => false end)) then Some (rev acc,tail) else None
  | _,_ => None end.
Fixpoint enumItems fuel (acc:list (string*nat)) ts :=
  match fuel,ts with
  | S n,Name x::more =>
    if absent acc x then
      let? (w,r) := match more with
        | Mark "@"::Name "weight"::Mark "("::Constant (Int (Zpos p))::Mark ")"::tail =>
          Some (Pos.to_nat p,tail)
        | _ => Some (1,more) end in
      let updated := (x,w)::acc in
      match r with Mark "}"::rest | Mark ","::Mark "}"::rest => Some (rev updated,rest)
      | Mark ","::tail => enumItems n updated tail | _ => None end
    else None
  | _,_ => None end.
Fixpoint readSpec fuel id ds minP ts : option (desc*tokens) :=
  match fuel with
  | 0 => None
  | S n =>
    let parse := readSpec n id ds 1 in
    let? (d,r) :=
      match ts with
      | Mark "("::more => let? (d,r) := parse more in let? tail := mark ")" r in Some (d,tail)
      | Name "array"::Mark "<"::more =>
        let? (u,r) := parse more in let? tail := mark ">" r in constraintOf n parse (arrayD u) tail
      | Name "struct"::Mark "{"::more =>
        let? (cs,tail) := readFields n parse "}" ";" [] more in Some (finiteRecord cs,tail)
      | Name "enum"::Mark "{"::more =>
        let? (vs,r) := enumItems n [] more in
        Some (D "" (Variant id) (Opt None None vs Strict Strict [] id) [],r)
      | Name x::more => let? t := typeOf ds x in constraintOf n parse t more
      | _ => None end in
    let fix next m lhs rest :=
      match m,rest with
      | S k,Mark op::tail => if minP <=? setPrec op then
        let? (rhs,suffix) := readSpec n id ds (S (setPrec op)) tail in
        let? merged := combineSet op lhs rhs in next k merged suffix else Some (lhs,rest)
      | _,_ => Some (lhs,rest) end in
    next n d r end.
Definition readType ds ts := readSpec (S (List.length ts)) 0 ds 1 ts.
Definition readAtom ds ts := readSpec (S (List.length ts)) 0 ds 3 ts.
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
Record headerInfo := Header {
  numberOf : nat; formals : fields; returns : desc; sourceBody : tokens }.
Definition headers := list (string*headerInfo).
Definition readFunction fuel ds i xs :=
  let? (ps,r) := match xs with
    | Mark ")"::more => Some ([],more)
    | _ => readFields fuel (readType ds) ")" "," [] xs end in
  let? (t,more) := match r with
    | Mark "->"::Name "void"::rest => Some (unitD,rest)
    | Mark "->"::rest => readType ds rest
    | _ => Some (unitD,r) end in
  let? (bs,tail) := blockTokens more in Some (Header i ps t bs,tail).
