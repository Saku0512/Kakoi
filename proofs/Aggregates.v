From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Values Verdicts.
Definition identityRule (a b:ty) (H:forall v, meaning a v -> meaning b v) :=
  @coerce a b H.
Definition asInner d e :=
  match d with D "" _ _ _ => e
  | D n t _ _ => MapOne (@identityRule t (Named n t) (fun v p => p)) e end.
Definition asOuter d e :=
  match d with D "" _ _ _ => e
  | D n t _ _ => MapOne (@identityRule (Named n t) t (fun v p => p)) e end.
Definition inferItem x :=
  if noVoid x then
    if anonymous (label x) && integral (label x) then Some (payload x) else observe x
  else None.
Definition assembleArray d vs :=
  let u := inner d in
  let e := fold_right (fun v => pushArray u (asInner d (tree v))) (nilArray u) vs in
  Expr (arrayD d) false e (option_map Array (traverse known vs)).
Definition makeArray d xs :=
  option_map (assembleArray d) (traverse (finalizeAt d) xs).
Fixpoint arrayWrites d i xs :=
  match xs with [] => Accepted []
  | v::tail => let! a := withinSite (ElementSite i) (checkWrite false d v) in
    let! rest := arrayWrites d (S i) tail in Accepted (a::rest) end.
Definition commonItem xs :=
  match xs with
  | [] => None
  | x::tail => let? first := inferItem x in
    let d := label first in
    if forallb (fun v => String.eqb (nominal (label v)) (nominal d)) tail then
      let w := fixedWidth (info (label x)) in
      match w with Some t => if anonymous d && forallb (fun v =>
        match fixedWidth (info (label v)) with Some u => eqTy t u | _ => false end) tail
        then Some (builtinD t) else Some d
      | None => Some d end
    else None end.
Definition arrayLiteral dst xs :=
  let! d := demand InvalidAggregate
    (match dst with Some t => lookup (children t) "" | None => commonItem xs end) in
  let! vs := arrayWrites d 0 xs in Accepted (assembleArray d vs).
(* Evaluate the original list, tagging each component with its canonical
   index. Only the completed data is permuted, never the computations. *)
Definition component := (nat * desc * expr)%type.
Fixpoint sourceLayout (vs:list component) : option (ty*term) :=
  match vs with
  | [] => Some (EmptyRecord,Lit EmptyRecord (RecordData []))
  | (i,d,v)::more =>
    let? (r,e) := sourceLayout more in
    match recordTy r as b return recordTy r = b -> option (ty*term) with
    | true => fun H => Some (FieldOf i (kind d) r,
        MapTwo (@fieldRule i (kind d) r H) (tree v) e)
    | false => fun _ => None end eq_refl
  end.
Definition rearrange t ids v :=
  match v with
  | RecordData xs =>
    let y := RecordData (map (fun i => (i,match find (fun p => Nat.eqb i (fst p)) xs with
      | Some (_,a) => a | None => Unit end)) ids) in
    if inhabits t y then ok y else fail CorrectionFailed
  | _ => fail CorrectionFailed end.
Lemma rearrange_safe r t ids x : meaning r x -> safe (meaning t) (rearrange t ids x).
Proof.
  intros _. destruct x;try exact Logic.I. unfold rearrange.
  destruct (inhabits _ _) eqn:E;[apply inhabits_ok;exact E|exact Logic.I].
Qed.
Definition recordLiteral dst (entries:list (string*expr)) :=
  let! fs := demand InvalidAggregate (match dst with
    | Some t => if recordTy (kind t) then Some (children t) else None
    | None => option_map canonicalFields
        (traverse (fun p => let? v := inferItem (snd p) in Some (fst p,label v)) entries) end) in
  if Nat.eqb (List.length fs) (List.length entries) then
    let ids := seq 0 (List.length fs) in
    let slots := List.combine ids fs in
    let! vs := visit (fun p => withinSite (FieldSite (fst p))
      (let! (i,(_,d)) := demand InvalidAggregate
          (find (fun row => String.eqb (fst p) (fst (snd row))) slots) in
       let! v := checkWrite false d (snd p) in Accepted (i,d,v))) entries in
    let! (r,e) := demand InvalidAggregate (sourceLayout vs) in let t := shapeFields 0 fs in
    let fact := let? xs := traverse (fun row => let? a := known (snd row) in
      Some (fst (fst row),a)) vs in resultValue (rearrange t ids (RecordData xs)) in
    Accepted (Expr (recordD fs) false
      (MapOne (@project r t (rearrange t ids) (@rearrange_safe r t ids)) e) fact)
  else refusal InvalidAggregate.
Fixpoint selectField i fs name e :=
  match fs with
  | [] => None
  | (x,d)::tail =>
    let r := shapeFields (S i) tail in let t := Named x (inner d) in
    if String.eqb x name then
      let selected := MapOne (@identityRule t (inner d) (fun _ p => p)) (MapOne (headRule i t r) e) in
      Some (d,asOuter d selected,i)
    else selectField (S i) tail name (MapOne (tailRule i t r) e) end.
Definition receiver e :=
  match e with
  | Get i => GetView i
  | MapOne u a => match build1 u (Literal Unit) with Observed _ => a | _ => e end
  | _ => e end.
Definition fieldOf a name :=
  if recordTy (kind (label a)) then
    let? (d,e,i) := selectField 0 (children (label a)) name (receiver (tree a)) in
    Some (Expr d false (MapOne (observeRule (kind d)) e) (app1 (Field i) a)) else None.
Definition selectAt a b :=
  if anonymous (label b) && integral (label b) then
    let? (d,e) := match kind (label a) with
    | Text => Some (simple Character, MapTwo (@binaryOp Text Integer Character Index ReadRune)
                   (receiver (tree a)) (raw b))
    | Vector t => let? d := lookup (children (label a)) "" in
        Some (d,asOuter d (MapTwo (itemRule t) (receiver (tree a)) (raw b)))
    | _ => None end in
    let? fact := match known a,known b with
      | Some x,Some y => let? w := resultValue (pairEval Index x y) in Some (Some w)
      | _,Some (Int i) => if (i <? 0)%Z then None else Some None
      | _,_ => Some None end in
    Some (Expr d false (MapOne (observeRule (kind d)) e) fact)
  else None.
Definition enumValue d name :=
  match kind d with
  | Variant id =>
    let vs := variants (info d) in
    let? j := find (fun i => String.eqb name (fst (nth i vs ("",1)))) (seq 0 (List.length vs)) in
    finalizeAt d (constantD d (Enum id j))
  | _ => None end.
Definition metaValue d name :=
  match plainSpan d with
  | Some s => match name,s with
    | "size",_ => literal (Int (sizeZ s))
    | "min",(l,_)::_ => finalizeAt d (constantD d (Int l))
    | "max",_::_ => finalizeAt d (constantD d (Int (snd (last s (0%Z,0%Z)))))
    | _,_ => None end
  | _ =>
    let? f := finitePool d in let xs := f tt in
    match name,xs with
    | "size",_ => literal (Int (Z.of_nat (List.length xs)))
    | _,v::vs =>
      let t := kind d in
      if comparable true t || eqTy t Real64 then
        let op := if String.eqb name "min" then Less else Greater in
        let elem := fold_left (fun x y => if cmp op (compareTy t x y) then x else y) vs v in
        let? a := fromValue d elem in finalizeAt d a else None
    | _,_ => None end end.
Definition drawExpr d :=
  let? e := drawOf d in Some (Expr d false (addLimits (kind d) (limits (info d)) e) None).
Definition counted n d :=
  let? a := drawExpr d in makeArray d (repeat a (Z.to_nat n)).
Definition typeofExpr candidate :=
  let? a := observe candidate in
  let d := label a in match kind d with
  | FamilyOf rs =>
    let text := fun i => match find (fun p => Nat.eqb i (identity (info (snd p)))) (children d) with
       | Some (x,_) => asciiCodes x | None => [] end in
    Some (Expr (simple Text) false (MapOne (textOfTag rs text) (tree a)) None)
  | _ => None end.
Fixpoint makeFields (i:nat) fs vs : option term :=
  match fs,vs with
  | [],[] => Some (Lit EmptyRecord (RecordData []))
  | (x,d)::tail,v::more =>
    let? rest := makeFields (S i) tail more in let r := shapeFields (S i) tail in
    let e := MapOne (@identityRule (inner d) (Named x (inner d)) (fun _ p => p))
             (asInner d (tree v)) in
    match recordTy r as b return recordTy r = b -> option term with
    | true => fun H => Some (MapTwo (@fieldRule i (Named x (inner d)) r H) e rest)
    | false => fun _ => None end eq_refl
  | _,_ => None end.
