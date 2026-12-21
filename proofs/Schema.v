From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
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
Definition asciiCodes s := map nat_of_ascii (list_ascii_of_string s).
Definition eqTy (t u:ty) := if sameTy t u then true else false.
Definition ordered op := match op with Equal|Unequal => false | _ => true end.
Definition cmpVal x y := match x,y with
  | Int a,Int b => Some (Z.compare a b) | Float a,Float b => SFcompare a b
  | Ratio a,Ratio b => Some (Qccompare a b) | Rune a,Rune b => Some (Nat.compare a b)
  | Truth a,Truth b => Some (Bool.compare a b) | Str a,Str b => Some (lexCompare a b)
  | Enum i a,Enum j b => if Nat.eqb i j then Some (Nat.compare a b) else None
  | _,_ => None end.
Fixpoint sequenceCmp (c:datum->datum->option comparison) a b :=
  match a,b with
  | [],[] => Some Eq | [],_ => Some Lt | _,[] => Some Gt
  | x::xs,y::ys => match c x y with Some Eq => sequenceCmp c xs ys | o => o end end.
Fixpoint compareTy (t:ty) (a b:datum) :=
  match t with
  | Named _ u => compareTy u a b
  | Vector u => match a,b with Array xs,Array ys => sequenceCmp (compareTy u) xs ys | _,_ => None end
  | EmptyRecord => Some Eq
  | FieldOf i t ts => match a,b with
    | RecordData ((_,x)::xs),RecordData ((_,y)::ys) => match compareTy t x y with
      | Some Eq => compareTy ts (RecordData xs) (RecordData ys) | o => o end
    | _,_ => None end
  | _ => cmpVal a b end.
Fixpoint comparable ord t :=
  match t with
  | Named _ u | Vector u => comparable ord u
  | FieldOf _ a b => negb ord && comparable false a && comparable false b
  | EmptyRecord | Variant _ => negb ord
  | Nothing | Real64 => false
  | _ => true end.
Definition sameValue t a b := cmp Equal (compareTy t a b).
Fixpoint distinctValues t xs := match xs with
  | [] => true | a::tail => negb (existsb (sameValue t a) tail) && distinctValues t tail end.
Fixpoint sortedValues t op xs := match xs with
  | x::tail => match tail with y::_ => cmp op (compareTy t x y) && sortedValues t op tail | [] => true end | _ => true end.
Definition integralTy t := match t with Integer | Finite _ => true | _ => false end.
Definition eraseWidth t := match t with Finite _ | FamilyOf _ => Integer | _ => t end.
Definition widthType (w:Z) (sgn:bool) :=
  let n := (2 ^ (if sgn then w-1 else w))%Z in
  Finite (interval (if sgn then (-n)%Z else 0%Z) (n-1)).
Definition primitive x :=
  match x with
  | "int" => Some Integer | "bool" => Some Boolean | "string" => Some Text
  | "float" => Some Real64 | "char" => Some Character | "rational" => Some Fraction
  | "i8" => Some (widthType 8 true) | "i16" => Some (widthType 16 true)
  | "i32" => Some (widthType 32 true) | "i64" => Some (widthType 64 true)
  | "u8" => Some (widthType 8 false) | "u16" => Some (widthType 16 false)
  | "u32" => Some (widthType 32 false) | "u64" => Some (widthType 64 false)
  | _ => None end.
Definition check := datum -> option bool.
Definition supply := unit -> list datum.
Record spanSpec := Span { low : option datum; high : option datum;
  lowClosed : bool; highClosed : bool; stride : Z }.
Inductive action := ClampTo (v:datum) | Strict | Repair (f:datum -> option datum) | Randomize | Invalidate | Evolve (x:string).
Record options := Config {
  extra : option check; pool : option supply; variants : list (string*nat);
  belowAct : action; aboveAct : action; limits : list request; identity : nat;
  scalarBounds:option spanSpec; fixedWidth:option ty; wholePolicy:bool }.
Definition Opt p xs vs a b rs i := Config p xs vs a b rs i None None false.
Definition defaults := Opt None None [] Strict Strict [] 0.
Inductive desc := D (name:string) (base:ty) (info:options) (components:list (string*desc)).
Definition kind d := match d with D _ t _ _ => t end.
Definition nominal d := match d with D x _ _ _ => x end.
Definition info d := match d with D _ _ i _ => i end.
Definition children d := match d with D _ _ _ cs => cs end.
Definition simple t := D "" t defaults [].
Definition intD := simple Integer.
Definition boolD := simple Boolean.
Definition unitD := simple Nothing.
Definition types := list (string*desc).
Definition builtinD t :=
  match t with Finite _ => D "" t (Config None None [] Strict Strict [] 0 None (Some t) false) []
  | _ => simple t end.
Definition typeOf (ds : types) x :=
  match primitive x with Some t => Some (builtinD t) | None => lookup ds x end.
Definition anonymous t := String.eqb (nominal t) "".
Definition inner t := if anonymous t then kind t else Named (nominal t) (kind t).
Definition arrayD t := D "" (Vector (inner t)) defaults [("",t)].
Fixpoint shapeFields i (cs : list (string*desc)) :=
  match cs with [] => EmptyRecord
  | (x,t)::tail => FieldOf i (Named x (inner t)) (shapeFields (S i) tail) end.
Definition recordD cs := D "" (shapeFields 0 cs) defaults cs.
Definition predicate d : check := fun v =>
  if inhabits (kind d) v then match extra (info d) with
    | Some p => p v | _ => Some true end else Some false.
Definition admits d v := match predicate d v with Some true => true | _ => false end.
Definition restrict d (p:check) domain :=
  let i := info d in
  D (nominal d) (kind d) (Config (Some (Sets.inter (predicate d) p)) domain
    (variants i) Strict Strict (limits i) (identity i) (scalarBounds i) (fixedWidth i) false) (children d).
Definition finitePool d :=
  let i := info d in
  let base := match pool i with
    | Some f => Some f
    | None => match kind d with
      | Finite s => Some (fun _ : unit => map Int (expandZ s))
      | Boolean => Some (fun _ : unit => [Truth false; Truth true])
      | Variant id => Some (fun _ : unit => map (Enum id) (seq 0 (List.length (variants i))))
      | _ => None end end in
  option_map (fun f => fun u => filter (admits d) (f u)) base.
Definition plainSpan d := match kind d, extra (info d) with
  | Finite s,None => Some s | _,_ => None end.
(* One layout for every permutation of the same field names. *)
Fixpoint insertField (p:string*desc) (fs:list (string*desc)) :=
  match fs with [] => [p] | h::tail =>
    match String.compare (fst p) (fst h) with
    | Lt => p::fs | _ => h::insertField p tail end end.
Definition canonicalFields := fold_right insertField [].
Definition slot := (string * (nat * desc))%type.
Fixpoint insertSlot (a:slot) (xs:list slot) :=
  match xs with [] => [a] | h::tail =>
    match String.compare (fst a) (fst h) with Lt => a::xs | _ => h::insertSlot a tail end end.
Fixpoint recordsOf (xs:list slot) : option (unit -> list (list (nat*datum))) :=
  match xs with
  | [] => Some (fun _ => [[]])
  | (_, (i,d))::tail =>
    let? src := finitePool d in let? more := recordsOf tail in
    Some (fun u => let rows := more u in
      flat_map (fun x => map (fun row => (i,x)::row) rows) (src u)) end.
Definition finiteRecord (declared:list (string*desc)) :=
  let fs := canonicalFields declared in
  let ids := seq 0 (List.length fs) in
  let slots := map (fun p => (fst (snd p),(fst p,snd (snd p)))) (List.combine ids fs) in
  let source := option_map (fun f => fun u =>
    map (fun row => RecordData (map (fun i =>
      (i,match find (fun p => Nat.eqb i (fst p)) row with Some (_,v) => v | _ => Unit end)) ids))
      (f u)) (recordsOf (fold_right insertSlot [] slots)) in
  D "" (shapeFields 0 fs) (Opt None source [] Strict Strict [] 0) fs.
Definition enumSeries d :=
  match plainSpan d with Some s => Some (spanSeries s) | None =>
    let? values := finitePool d in checkedSeries (kind d) (values tt) end.
Definition ticketsOf d :=
  let? vals := finitePool d in
  Some (flat_map (fun v => match v with
    | Enum _ i => repeat v (snd (nth i (variants (info d)) ("",1)))
    | _ => [v] end) (vals tt)).
Definition drawOf d :=
  match plainSpan d with
  | Some s => if (0 <? sizeZ s)%Z then Some (Pick s) else None
  | None => let? xs := ticketsOf d in listLottery (kind d) xs end.
Definition setPrec op := match op with "|" => 1 | "&" | "DIFF" => 2 | _ => 0 end.
Definition commonWidth a b :=
  match fixedWidth (info a),fixedWidth (info b) with
  | Some t,Some u => if eqTy t u then Some t else None
  | _,_ => None end.
Definition stableZero d :=
  match kind d with
  | Real64 => match predicate d (Float (S754_zero true)),predicate d (Float (S754_zero false)) with
    | Some a,Some b => Bool.eqb a b | _,_ => false end
  | _ => true end.
Lemma stable_scalar d : kind d = Real64 -> stableZero d = true ->
  predicate d (Float (S754_zero true)) = predicate d (Float (S754_zero false)).
Proof.
  intro E. unfold stableZero. rewrite E.
  destruct (predicate _ _) as [[]|],(predicate _ _) as [[]|];congruence || discriminate.
Qed.
Definition asSet d :=
  match kind d with
  | FamilyOf rows =>
    let s := fold_right unionZ [] (map (fun r => interval (lo r) (hi r)) rows) in
    let base := simple (Finite s) in
    match extra (info d) with None => base | Some test =>
      restrict base (fun v => match v with
        | Int z => match find (fun r => contains r z) rows with
          | Some r => test (FamilyData (key r) z) | None => Some false end
        | _ => Some false end) (finitePool base) end
  | _ => d end.
(* An ordinary set operator discards both declarations' outer limits.
   Existing items still carry their own counters in the machine. *)
Definition enumerationCompare t a b :=
  let byLength := fun i j => match Nat.compare i j with
      | Eq => compareTy t a b | c => Some c end in
  match a,b with
  | Str x,Str y => byLength (List.length x) (List.length y)
  | Array x,Array y => byLength (List.length x) (List.length y)
  | _,_ => compareTy t a b end.
Fixpoint mergeValues t xs ys :=
  match xs with
  | [] => ys
  | x::tail =>
    let fix place zs :=
      match zs with
      | [] => xs
      | y::more => match enumerationCompare t x y with
        | Some Lt => x::mergeValues t tail zs
        | Some Eq => x::mergeValues t tail more
        | _ => y::place more end end in place ys end.
Definition combineSet op leftType rightType :=
  let a := asSet leftType in let b := asSet rightType in
  let xs := plainSpan a in let ys := plainSpan b in
  let width := commonWidth a b in
  match xs,ys with
  | Some x,Some y => Some (D "" (Finite (match op with
      | "|" => unionZ x y | "&" => interZ x y | _ => diffZ x y end))
      (Config None None [] Strict Strict [] 0 None width false) [])
  | _,_ =>
    let t := eraseWidth (kind a) in
    if eqTy t (eraseWidth (kind b)) && stableZero a && stableZero b then
      let test := (match op with "|" => @Sets.union datum | "&" => @Sets.inter datum
                     | _ => @Sets.diff datum end) (predicate a) (predicate b) in
      let source := match finitePool a,finitePool b,op with
        | Some x,Some y,"|" => Some (fun u => mergeValues t (x u) (y u))
        | _,_,"|" => None | Some x,_,_ => Some x | _,Some y,"&" => Some y | _,_,_ => None end in
      Some (D "" t (Config (Some test) source (variants (info a)) Strict Strict [] 0 None width false) (children a))
    else None end.
Theorem set_outer_limits op x y d : combineSet op x y = Some d -> limits (info d) = [].
Proof.
  unfold combineSet. destruct (plainSpan (asSet x)),(plainSpan (asSet y));
    try destruct (_ && _);inversion 1;reflexivity.
Qed.
Definition signedConst t : reader datum := fun ts =>
  match ts with
  | Constant (Int _)::_ | Mark "-"::Constant (Int _)::_ =>
    let? (z,tail) := signed ts in
    match t,tail with
    | Fraction,Mark "/"::Constant (Int (Zpos p))::r => Some (Ratio (Q2Qc (z # p)),r)
    | Fraction,Mark "/"::_ => None
    | Fraction,_ => Some (Ratio (Q2Qc (inject_Z z)),tail)
    | _,_ => if integralTy t then Some (Int z,tail) else None end
  | Mark "-"::Constant (Float f)::r => if eqTy t Real64 then Some (Float (SFopp f),r) else None
  | h::r => let? v := atom h in if inhabits t v then Some (v,r) else None
  | _ => None end.
Definition withStep a b lc hc ts :=
  match ts with
  | Name "step"::Constant (Int z)::tail =>
    match a with Some (Int _) => if lc && (0 <? z)%Z then Some (Span a b lc hc z,tail) else None
    | _ => None end
  | _ => Some (Span a b lc hc 1,ts) end.
Definition oneRange t lc ts :=
  let? (lo,r) := match ts with
    | Mark ".."::_ => Some (None,ts) | _ =>
      let? (v,r) := signedConst t ts in Some (Some v,r) end in
  match r with
  | Mark ".."::tail =>
    let? (hi,rest) := match tail with
      | Mark "]"::_ | Mark ")"::_ | Mark ","::_ | Mark "|"::_ | Name "step"::_ => Some (None,tail)
      | _ => let? (w,z) := signedConst t tail in Some (Some w,z) end in
    withStep lo hi lc (negb (match rest with Mark ")"::_ => true | _ => false end)) rest
  | _ => Some (Span lo lo true true 1,r) end.
Definition inRange s v :=
  (match low s with None => true | Some x =>
     cmp (if lowClosed s then AtLeast else Greater) (cmpVal v x) end) &&
  (match high s with None => true | Some y =>
     cmp (if highClosed s then AtMost else Less) (cmpVal v y) end) &&
  match low s,v with
  | Some (Int z),Int n => Z.eqb ((n-z) mod stride s) 0
  | _,Float S754_nan => false | _,_ => true end.
Definition intSpan t s :=
  let min := match t with Finite ((a,_)::_) => Some a | _ => None end in
  let max := match t with Finite ((_::_) as xs) => Some (snd (last xs (0%Z,0%Z))) | _ => None end in
  let? a := match low s with Some (Int z) => Some (if lowClosed s then z else (z+1)%Z)
                       | _ => min end in
  let? b := match high s with Some (Int z) => Some (if highClosed s then z else (z-1)%Z)
                        | _ => max end in
  Some (strideZ a b (stride s)).
Fixpoint traverse {A B} (f:A -> option B) xs :=
  match xs with [] => Some [] | x::tail =>
    let? a := f x in let? l := traverse f tail in Some (a::l) end.
Fixpoint alternatives fuel t lc ts :=
  match fuel with
  | 0 => None
  | S n =>
    let? (a,r) := oneRange t lc ts in
    match r with
    | Mark "|"::more => let? (xs,tail) := alternatives n t true more in Some (a::xs,tail)
    | Mark "]"::tail => Some ( [a],tail)
    | Mark ")"::tail => Some ([Span (low a) (high a) lc false (stride a)],tail)
    | _ => None end end.
Definition enumerateSpan s :=
  match low s,high s with
  | Some (Rune a),Some (Rune b) => Some (fun _ : unit => map Rune (seq a (S b-a)))
  | Some a,Some b => if cmp Equal (cmpVal a b) then
      Some (fun _ : unit => [match a with Float (S754_zero _) => Float (S754_zero false) | _ => a end])
      else None
  | _,_ => None end.
Fixpoint insertValue t v xs :=
  match xs with [] => [v] | h::tail =>
    match enumerationCompare t v h with Some Eq => xs | Some Lt => v::xs | _ => h::insertValue t v tail end end.
Definition baseConstraint d alts :=
  let p := fun v => Some (existsb (fun s => inRange s v) alts) in
  let t := kind d in
  if integralTy t then
    match traverse (intSpan t) alts with
    | Some parts =>
      let zs := fold_right unionZ [] parts in
      let i := info d in
      D (nominal d) (Finite (match t with Finite xs => interZ xs zs | _ => zs end))
        (Config (extra i) None [] Strict Strict (limits i) (identity i) None (fixedWidth i) false) []
    | None => restrict d p (finitePool d) end
  else let source := match traverse enumerateSpan alts with
    | Some parts => Some (fun u => fold_right (insertValue t) [] (flat_map (fun f => f u) parts))
    | None => finitePool d end in restrict d p source.
Definition constrain d alts :=
  let r := baseConstraint d alts in let i := info r in
  let bounds := match alts,extra (info d) with [s],None => Some s | _,_ => None end in
  D (nominal r) (kind r)
    (Config (extra i) (pool i) (variants i) Strict Strict (limits i) (identity i)
       bounds (fixedWidth i) false) (children r).
Definition endpoints d :=
  match kind d with
  | Finite ((l,h)::tail) => Some (Span (Some (Int l))
      (Some (Int (snd (last tail (l,h))))) true true 1)
  | Finite [] => None
  | _ => scalarBounds (info d) end.
Definition isBoundedSide d (under:bool) :=
  match kind d with Boolean | Text | Vector _ | Variant _ | FieldOf _ _ _ | EmptyRecord => false
  | _ => match endpoints d with
    | Some s => match (if under then low s else high s) with Some _ => true | _ => false end
    | None => false end end.
Lemma predicate_shape d v : predicate d v = Some true -> meaning (kind d) v.
Proof.
  unfold predicate. destruct (inhabits _ _) eqn:H;[intro;apply inhabits_ok;assumption|discriminate].
Qed.
Definition randomFor t d :=
  match plainSpan d with
  | Some s => match (0 <? sizeZ s)%Z as b return (0 <? sizeZ s)%Z = b -> option unaryRule with
    | true => fun H => Some (@randomSpan t s (proj1 (Z.ltb_lt _ _) H))
    | _ => fun _ => None end eq_refl
  | None =>
    let? vs := ticketsOf d in
    match vs with
    | [] => None
    | x::xs =>
      match forallb (inhabits (kind d)) (x::xs) as b return
        forallb (inhabits (kind d)) (x::xs) = b -> option unaryRule with
      | true => fun H => Some (@randomRule t (kind d) (predicate d) (predicate_shape d)
        (drawList x xs) (drawList_ok (kind d) x xs H))
      | _ => fun _ => None end eq_refl end end.
