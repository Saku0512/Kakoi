From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Expressions.
(* Split declarations before elaboration. Semicolons inside records, odds
   blocks and branch policies are not declaration terminators. *)
Fixpoint splitDecl (isFn:bool) n (ts:tokens) : option (tokens*tokens) :=
  match ts with
  | [] => None
  | h::tail =>
    let more := fun k f => let? (p,r) := splitDecl f k tail in Some (h::p,r) in
    match h,n with
    | Mark ";",0 => if isFn then None else Some ([h],tail)
    | Mark "{",0 => if isFn then let? (p,r) := matching 0 tail in
        Some (h::p++[Mark "}"],r) else more 1 false
    | Mark "{",_ => more (S n) isFn
    | Mark "}",S k => more k isFn
    | _,_ => more n isFn end end.
Record sourceDecl := Raw { idOf:nat; tag:string; spelling:string; rhs:tokens }.
Fixpoint separate fuel (acc:list (string*sourceDecl)) ts :=
  match fuel,ts with
  | _,[] => Some (rev acc)
  | S k,Name kw::Name x::sep::more =>
    let fn := String.eqb kw "fn" in
    if absent acc x && negb (String.eqb x "print") &&
       (if fn then match sep with Mark "(" => true | _ => false end
        else match sep with Name "is" => true | _ => false end) then
      let? (body,tail) := splitDecl fn 0 more in
      let id := if String.eqb x "main" then 0 else S (List.length acc) in
      separate k ((x,Raw id kw x body)::acc) tail
    else None
  | _,_ => None end.
Definition attr id k ts :=
  match k,ts with
  | "immortal",_ => Some ([],ts)
  | "expires",Mark "("::Constant (Int (Zpos n))::Name unit::Mark ")"::r =>
    Some ([Req [] id Duration (Pos.to_nat n * (if String.eqb unit "min" then 60 else 1))],r)
  | "uses",Mark "("::Constant (Int n)::Mark ")"::r =>
    Some ([Req [] id ReadLimit (Z.to_nat n)],r)
  | "writes",Mark "("::Constant (Int n)::Mark ")"::r =>
    Some ([Req [] id WriteLimit (Z.to_nat n)],r)
  | _,_ => None end.
Fixpoint attributes fuel id seen rs ts :=
  match fuel,ts with
  | S k,Mark "@"::Name x::rest =>
    if existsb (String.eqb x) seen then None else
    let? (more,r) := attr id x rest in attributes k id (x::seen) (more++rs) r
  | _,[Mark ";"] => if existsb (String.eqb "immortal") seen then
      match rs with [] => Some [] | _ => None end else Some rs
  | _,_ => None end.
Definition view d := D "" (eraseWidth (kind d)) defaults (children d).
Definition pureExpr ds helpers d ts :=
  let? (a,r) := pureCalls ds helpers (fun g => parseExpr (S (List.length ts)) ds helpers g 1)
    [[("value",Local 0 (view d) false None)]] ts in
  if pureTerm (Nat.eqb 0) false (tree a) then Some (a,r) else None.
Definition withPredicate ds helpers d ts :=
  match ts with
  | Name "where"::tail =>
    let? (a,rest) := match tail with
      | Mark "{"::more => let? (a,r) := pureExpr ds helpers d more in
         let? next := mark "}" r in Some (a,next)
      | _ => pureExpr ds helpers d tail end in
    if eqTy (kind (label a)) Boolean then
      let p := fun v => match deterministic (tree a) (match v with FamilyData _ z => Int z | _ => v end) with Some (Truth b) => Some b | _ => None end in
      Some (restrict d p (finitePool d),rest)
    else None
  | _ => Some (d,ts) end.
Definition builtIn d name :=
  match name with
  | "strict" => Some Strict | "die" => Some Invalidate
  | "random" => let? _ := drawOf d in Some Randomize
  | _ => match plainSpan d with
    | Some [(l,h)] =>
      let? f := match name with
        | "clamp" => Some (Intervals.clamp l h) | "wrap" => Some (Intervals.wrap l h)
        | "bounce" => Some (Intervals.bounce l h) | _ => None end in
      Some (Repair (repairWith f))
    | _ => None end end.
Definition reset d ts :=
  let? (v,r) := signedConst (eraseWidth (kind d)) ts in
  let? tail := mark ")" r in
  if admits d v then Some (Repair (fun _ => Some v),tail) else None.
Definition readAction ds helpers d ts :=
  match ts with
  | Name "evolve"::Mark "("::Name x::Mark ")"::Mark ";"::rest => Some (Evolve x,rest)
  | Name "respawn"::Mark "("::xs => let? (a,r) := reset d xs in
    let? tail := mark ";" r in Some (a,tail)
  | Name x::Mark ";"::rest =>
    match builtIn d x with Some a => Some (a,rest)
    | None => if String.eqb x "value" then Some (Repair (@Some datum),rest) else None end
  | _ =>
    let? (a,r) := pureExpr ds helpers d ts in let? tail := mark ";" r in
    if anonymous (label a) && eqTy (eraseWidth (kind (label a))) (eraseWidth (kind d))
    then Some (Repair (deterministic (raw a)),tail) else None end.
Definition capPoint v := match v with
  | Float (S754_zero _) => Float (S754_zero false) | _ => v end.
Definition clampPair d :=
  match kind d,scalarBounds (info d) with
  | Finite [(l,h)],_ => match extra (info d) with None =>
      Some (ClampTo (Int l),ClampTo (Int h)) | _ => None end
  | Real64,Some s | Fraction,Some s =>
    let? a := low s in let? b := high s in
    if lowClosed s && highClosed s && cmp AtMost (cmpVal a b) && admits d a && admits d b
    then Some (ClampTo (capPoint a),ClampTo (capPoint b)) else None
  | _,_ => None end.
Definition directional ds helpers d k ts :=
  let under := String.eqb k "underflow" in
  if isBoundedSide d under then
    match ts with Name "clamp"::Mark ";"::tail =>
      let? (l,h) := clampPair d in Some (if under then l else h,tail)
    | _ => readAction ds helpers d ts end else None.
Definition policies ds helpers d ts :=
  match ts with
  | Mark "=>"::Name "clamp"::r => let? (l,h) := clampPair d in Some (l,h,r)
  | Mark "=>"::Name "respawn"::Mark "("::r => let? (a,tail) := reset d r in Some (a,a,tail)
  | Mark "=>"::Name x::r => let? a := builtIn d x in Some (a,a,r)
  | Mark "{"::Name k::Mark "=>"::r =>
    let? (a,tail) := directional ds helpers d k r in
    let? (b,more) := match tail with
      | Name l::Mark "=>"::next => if String.eqb k l then None else directional ds helpers d l next
      | _ => Some (Strict,tail) end in
    let? rest := mark "}" more in
    if String.eqb k "underflow" then Some (a,b,rest) else Some (b,a,rest)
  | _ => Some (Strict,Strict,ts) end.
Fixpoint members (ds:types) (acc:types) ts :=
  match ts with
  | Name x::Mark "|"::tail => let? d := lookup ds x in members ds ((x,d)::acc) tail
  | Name x::tail => let? d := lookup ds x in Some (rev ((x,d)::acc),tail)
  | _ => None end.
Definition tagAction (cs:types) a :=
  match a with
  | Strict => Some Stop | Evolve x => let? d := lookup cs x in Some (Jump (identity (info d)))
  | ClampTo _ => Some Cap | _ => None end.
Definition rowOf cs d :=
  match plainSpan d with
  | Some [(l,h)] =>
    let i := info d in let? a := tagAction cs (belowAct i) in let? b := tagAction cs (aboveAct i) in
    Some (Row (identity i) l h a b)
  | _ => None end.
Definition familySpec ds ts :=
  let? (cs,r) := members ds [] ts in
  let? rows := traverse (fun p => rowOf cs (snd p)) cs in
  if familyOK rows then
    let pool := fun _ : unit => map (fun z => match find (fun row => contains row z) rows with
        | Some row => FamilyData (key row) z | None => Unit end)
        (expandZ (fold_right unionZ [] (map (fun row => interval (lo row) (hi row)) rows))) in
    Some (D "" (FamilyOf rows) (Opt None (Some pool) [] Strict Strict [] 0) cs,r) else None.
Definition declaration ds helpers a :=
  let? (d,ts) := if String.eqb (tag a) "family" then familySpec ds (rhs a)
    else readSpec (S (List.length (rhs a))) (idOf a) ds 1 (rhs a) in
  let? (u,r) := withPredicate ds helpers d ts in
  let? (l,h,tail) := match kind u with FamilyOf _ => Some (Strict,Strict,r)
                     | _ => policies ds helpers u r end in
  let i := info u in let? attrs := attributes (S (List.length tail)) (idOf a) [] (limits i) tail in
  let whole := match r with
    | Mark "=>"::Name x::_ => negb (String.eqb x "clamp" || String.eqb x "wrap" || String.eqb x "bounce")
    | _ => false end in
  Some (D (spelling a) (kind u) (Config (extra i) (pool i) (variants i) l h attrs (idOf a)
       (scalarBounds i) (fixedWidth i) whole) (children u)).
Definition available ds (fns:list sourceDecl) :=
  flat_map (fun a => match readFunction (S (List.length (rhs a))) ds (idOf a) (rhs a) with
    | Some (h,[]) => [(spelling a,h)] | _ => [] end) fns.
Definition pass (ds:types) (defs:list sourceDecl) fns :=
  let helpers := available ds fns in
  fold_left (fun acc a => if absent acc (spelling a) then
    match declaration acc helpers a with Some d => (spelling a,d)::acc | None => acc end
    else acc) defs ds.
Fixpoint resolveTypes fns n (ds:types) (defs:list sourceDecl) :=
  if Nat.eqb (List.length ds) (List.length defs) then Some ds else
  match n with 0 => None | S k =>
    let more := pass ds defs fns in
    if Nat.eqb (List.length ds) (List.length more) then None else resolveTypes fns k more defs end.
Definition needsFamily d := match belowAct (info d),aboveAct (info d) with
  | Evolve _,_ | _,Evolve _ => true | _,_ => false end.
Definition hasFamily (ds:types) x :=
  existsb (fun p => match kind (snd p) with
    | FamilyOf _ => negb (absent (children (snd p)) x) | _ => false end) ds.
Definition collect (fuel:nat) ts :=
  let? decls := separate (S (List.length ts)) [] ts in
  let '(fns,defs) := partition (fun d => String.eqb (tag d) "fn") (map snd decls) in
  let? ds := resolveTypes fns (List.length defs) [] defs in
  if forallb (fun p => negb (needsFamily (snd p)) || hasFamily ds (fst p)) ds then
    let? fs := traverse (fun a =>
      let? (f,r) := readFunction fuel ds (idOf a) (rhs a) in
      match r with [] => Some (spelling a,f) | _ => None end) fns in Some (ds,fs)
  else None.
