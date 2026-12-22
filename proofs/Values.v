From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export SourceTypes.
Record expr := Expr { label : desc; pending : bool; tree : term; known : option datum }.
Record binding := Bind { index:nat; localType:desc; mutable:bool; fact:option datum; hint:option desc; flowFact:bool }.
Definition Local i t m v := Bind i t m v None m.
Definition scope := list (string*binding).
Definition scopes := list scope.
Fixpoint local (env : scopes) x :=
  match env with [] => None | frame::outer =>
    match lookup frame x with None => local outer x | r => r end end.

Definition constantD t v := Expr t false (Lit (kind t) v) (Some v).
Definition fromValue d v :=
  let? e := assertValue (kind d) v in Some (Expr d false e (Some v)).
Definition literal v :=
  match v with
  | Int _ => Some (constantD intD v) | Truth _ => Some (constantD boolD v)
  | Str _ => Some (constantD (simple Text) v) | Float _ => Some (constantD (simple Real64) v)
  | Rune _ => Some (constantD (simple Character) v) | Ratio _ => Some (constantD (simple Fraction) v)
  | _ => None end.
Definition noVoid a := negb (eqTy (kind (label a)) Nothing).
Definition integral d := integralTy (kind d).
Definition raw a := if pending a then
  match kind (label a) with FamilyOf _ => MapOne unwrapRule (tree a) | _ => tree a end else
  match kind (label a) with Finite _ => Forget (tree a)
  | FamilyOf rs => MapOne (stripRule rs) (tree a) | _ => tree a end.
Definition payload a :=
  let s := label a in
  let base := match kind s with
    | Variant id => Opt None None (variants (info s)) Strict Strict [] id
    | _ => defaults end in
  Expr (D "" (eraseWidth (kind s)) base (children s)) false (raw a)
    (match known a with Some (FamilyData _ z) => Some (Int z) | other => other end).
Definition merge x y :=
  if anonymous x then Some y else
  if anonymous y || String.eqb (nominal x) (nominal y) then Some x else None.
Definition addLimits t rs e := match rs with [] => e | _ => MapOne (decorate t rs) e end.
Definition whole (t:ty) v :=
  match t,v with
  | Integer,Int _ | Finite _,Int _ | Boolean,Truth _ | Character,Rune _
  | Fraction,Ratio _ | Real64,Float _ | Text,Str _ => true
  | _,_ => inhabits t v end.
Definition rangeOf a :=
  match known a with Some (Int z) => Some [(z,z)]
  | _ => if pending a && negb (anonymous (label a)) then None else plainSpan (label a) end.
Definition subset x y := match diffZ x y with [] => true | _ => false end.
(* The ticket list already exists for a finite lottery. Do not expand
   symbolic integer ranges, or infer a support from a pending operation. *)
Definition ticketsPass dst a :=
  match tree a with
  | @Lottery ((_::_) as vs) _ _ _ => forallb (admits dst) vs
  | _ => false end.
Definition covered a dst :=
  let src := label a in
  let pass := (negb (pending a) || match kind dst,extra (info dst) with Finite _,_ | _,Some _ => false | _,_ => true end) && eqTy (kind src) (kind dst) &&
    match extra (info dst) with
    | None => true
    | Some _ => negb (anonymous dst) && String.eqb (nominal src) (nominal dst) &&
                Nat.eqb (identity (info src)) (identity (info dst)) end in
  match known a with
  | Some v => admits dst v
  | _ => pass || match rangeOf a,plainSpan dst with Some x,Some y => subset x y | _,_ => ticketsPass dst a end end.
Definition actionFor d v :=
  let i := info d in
  let lo := belowAct i in let hi := aboveAct i in
  if wholePolicy i then lo else
  match endpoints d with
  | None => Strict
  | Some s =>
    let under := match low s with None => false
      | Some z => cmp (if lowClosed s then Less else AtMost) (cmpVal v z) end in
    let over := match high s with None => false
      | Some z => cmp (if highClosed s then Greater else AtLeast) (cmpVal v z) end in
    if under then lo else if over then hi else Strict end.
Definition repair d v := match actionFor d v with
  | Repair f => f v | ClampTo y => Some y | _ => None end.
Definition resultValue {A} (r:result A) := match r with ok v => Some v | _ => None end.
Definition validate t (p:check) (fixup:datum -> option datum) v :=
  match finishValue t p fixup v with
  | ok w => if inhabits t w then ok w else fail CorrectionFailed
  | _ => fail CorrectionFailed end.
Definition validateRule (a t:ty) (p:check) (f:datum -> option datum) : unaryRule.
Proof.
  refine (@project a t (validate t p f) _). intros v H. unfold validate.
  destruct (finishValue _ _ _ _) as [w| |];try exact Logic.I.
  destruct (inhabits _ _) eqn:E;[apply inhabits_ok;exact E|exact Logic.I].
Defined.
(* A zero read limit is public. Do not let propagation of a binding's
   initializer choose a diagnostic before permission checking runs. *)
Definition blockedFact t :=
  existsb (fun r => match Runtime.kind r with
    | ReadLimit => Nat.eqb (amount r) 0 | _ => false end) (limits (info t)).
Definition visibleFact v := if blockedFact (localType v) then None else fact v.
Definition variable v :=
  let t := localType v in let direct := Expr t false (Get (index v)) (visibleFact v) in
  match hint v with None => direct | Some u =>
    Expr u false (MapOne (validateRule (eraseWidth (kind t)) (kind u)
        (predicate u) (fun _ => None)) (raw direct)) (visibleFact v) end.
Definition corrects a := match a with Repair _ | ClampTo _ => true | _ => false end.
Definition allowPolicy dst a :=
  let i := info dst in
  let both := corrects (belowAct i) && corrects (aboveAct i) in
  match known a with
  | Some v => corrects (actionFor dst v)
  | None => match kind dst,rangeOf a,extra i with
  | Finite [(l,h)],Some xs,None =>
    forallb (fun p => ((l <=? fst p)%Z || corrects (belowAct i)) &&
                       ((snd p <=? h)%Z || corrects (aboveAct i))) xs
  | Finite [_],None,None => both
  | Finite _,_,_ => wholePolicy i && both
  | Real64,_,_ => wholePolicy i && both
  | _,_,_ => both end end.
Definition familyLimits d n :=
  match find (fun p => Nat.eqb n (identity (info (snd p)))) (children d) with
  | Some (_,m) => limits (info m) | _ => [] end.
Definition deferred rs a :=
  if pending a then tree a else MapOne (deferRule rs) (tree a).
Definition intoFamily d a rs :=
  let src := label a in
  match familyOK rs as b return familyOK rs = b -> option term with
  | false => fun _ => None
  | true => fun H =>
    let route := fun e => MapOne (@routeRule rs (familyLimits d) H) e in
    let? e :=
      if eqTy (kind src) (FamilyOf rs) && String.eqb (nominal src) (nominal d)
      then Some (if pending a then route (tree a) else tree a)
      else if integral src then
        match lookup (children d) (nominal src) with
        | Some m => Some (route (MapOne (startRule (identity (info m))) (raw a)))
        | None =>
          if anonymous src &&
            covered a (simple (Finite (fold_right unionZ [] (map (fun r => interval (lo r) (hi r)) rs))))
          then Some (MapOne (@injectRule rs (familyLimits d) H) (raw a)) else None end
      else None in
    match extra (info d) with
    | None => Some e
    | Some _ => Some (MapOne (validateRule (FamilyOf rs) (FamilyOf rs)
                       (predicate d) (fun _ => None)) e) end end eq_refl.
Definition finishOrdinary (explicit:bool) dst a :=
  let src := label a in let t := kind dst in let u := kind src in
  if (anonymous src || String.eqb (nominal src) (nominal dst)) &&
     eqTy (eraseWidth u) (eraseWidth t) then
    let ok := covered a dst in
    let candidate := if integral src then raw a else tree a in
    if ok && eqTy u t && negb (pending a && integral src) then
      Some (Expr dst false (tree a) (known a))
    else if eqTy t Integer && match extra (info dst) with None => true | _ => false end then
      Some (Expr dst false candidate (known a))
    else if ok || ((explicit || negb (eqTy t Boolean)) && allowPolicy dst a) then
      let? fact := match known a with
        | None => Some None
        | Some v => let? w := resultValue (validate t (predicate dst) (repair dst) v) in Some (Some w)
        end in
      Some (Expr dst false (MapOne (validateRule (eraseWidth u) t (predicate dst)
                                      (repair dst)) candidate) fact)
    else match belowAct (info dst),aboveAct (info dst) with
      | Randomize,Randomize => if explicit || negb (eqTy t Boolean) then
        let? rule := randomFor (eraseWidth u) dst in Some (Expr dst false (MapOne rule candidate) None)
        else None
      | _,_ => None end
  else None.
Definition finishAt explicit dst a :=
  let? v := match kind dst with
    | FamilyOf rs => let? e := intoFamily dst a rs in Some (Expr dst false e None)
    | _ => finishOrdinary explicit dst a end in
  Some (Expr dst false (addLimits (kind dst) (limits (info dst)) (tree v)) (known v)).
Definition finalizeAt := finishAt false.
Definition observe a := if pending a then finalizeAt (label a) a else Some a.
Definition app1 u a := let? v := known a in resultValue (unaryEval u v).
Definition app2 o a b := let? v := known a in let? w := known b in resultValue (pairEval o v w).
Definition toRatio a :=
  if anonymous (label a) && integral (label a) then
    Some (Expr (simple Fraction) false (MapOne (@unaryOp Integer Fraction ToQ AsRatio) (raw a)) (app1 ToQ a))
  else None.
Definition unaryExpr (negate : bool) a :=
  let d := label a in let t := kind d in
  if negate then
    let? e := match t with
      | Integer | Finite _ => Some (Negate (raw a))
      | FamilyOf rs => Some (MapTwo (pendingRule Sub false) (Lit Integer (Int 0)) (deferred rs a))
      | Real64 => Some (MapOne (@unaryOp Real64 Real64 Minus FloatMinus) (tree a))
      | Fraction => Some (MapOne (@unaryOp Fraction Fraction Minus RatMinus) (tree a))
      | _ => None end in
    Some (Expr (if anonymous d && integral d then intD else d) true e (app1 Minus a))
  else if eqTy t Boolean then Some (Expr d true (Invert (tree a)) (app1 Not a)) else None.
Definition arithRule t op :=
  match t with
  | Real64 => match op as k return option binaryRule with
    | Rem => None
    | Add => Some (@binaryOp Real64 Real64 Real64 (NumOp Add) (FloatArith (a:=Add) ltac:(discriminate)))
    | Sub => Some (@binaryOp Real64 Real64 Real64 (NumOp Sub) (FloatArith (a:=Sub) ltac:(discriminate)))
    | Mul => Some (@binaryOp Real64 Real64 Real64 (NumOp Mul) (FloatArith (a:=Mul) ltac:(discriminate)))
    | Div => Some (@binaryOp Real64 Real64 Real64 (NumOp Div) (FloatArith (a:=Div) ltac:(discriminate))) end
  | Fraction => match op with
    | Rem => None
    | Add => Some (@binaryOp Fraction Fraction Fraction (NumOp Add) (RatArith (a:=Add) ltac:(discriminate)))
    | Sub => Some (@binaryOp Fraction Fraction Fraction (NumOp Sub) (RatArith (a:=Sub) ltac:(discriminate)))
    | Mul => Some (@binaryOp Fraction Fraction Fraction (NumOp Mul) (RatArith (a:=Mul) ltac:(discriminate)))
    | Div => Some (@binaryOp Fraction Fraction Fraction (NumOp Div) (RatArith (a:=Div) ltac:(discriminate))) end
  | _ => None end.
Definition hull a :=
  match rangeOf a with Some ((l,h)::tail) => Some (l,snd (last ((l,h)::tail) (l,h))) | _ => None end.
Definition inferred op x y :=
  match hull x,hull y with
  | Some (a,b),Some (c,d) =>
    match op with
    | Add => simple (Finite (interval (a+c) (b+d)))
    | Sub => simple (Finite (interval (a-d) (b-c)))
    | Mul => simple (Finite (interval (Z.min (Z.min (a*c) (a*d)) (Z.min (b*c) (b*d)))
                                  (Z.max (Z.max (a*c) (a*d)) (Z.max (b*c) (b*d)))))
    | _ => intD end
  | _,_ => intD end.
Definition zeroDivisor op y :=
  match op,known y with
  | Div,Some (Int 0) | Rem,Some (Int 0) => true
  | Div,Some (Ratio q) => Qeq_bool q 0
  | _,_ => false end.
Definition sameOrigin x y :=
  match tree x,tree y with Get i,Get j => Nat.eqb i j | _,_ =>
    match known x,known y with
    | Some (FamilyData i _),Some (FamilyData j _) => Nat.eqb i j
    | _,_ => false end end.
Definition familyOffset d rs op (first:bool) x y :=
  if (anonymous (label y) && integral (label y)) ||
     (eqTy (kind (label y)) (FamilyOf rs) && sameOrigin x y) then
    let e := deferred rs x in let u := raw y in
    Some (Expr d true (if first then MapTwo (pendingRule op true) e u
                       else MapTwo (pendingRule op false) u e) None)
  else None.
Definition infix op x y :=
  let? dst := merge (label x) (label y) in
  let a := payload x in let b := payload y in let t := kind (label a) in
  if eqTy t (kind (label b)) && noVoid x then
    match op with
    | Math o => if zeroDivisor o y then None else
      match kind (label x),kind (label y) with
      | FamilyOf rs,_ => familyOffset dst rs o true x y
      | _,FamilyOf rs => familyOffset dst rs o false y x
      | _,_ =>
        let? e := if eqTy t Integer then Some (Bin op (tree a) (tree b)) else
          let? rule := arithRule t o in Some (MapTwo rule (tree a) (tree b)) in
        Some (Expr (if anonymous dst && eqTy t Integer then inferred o x y else dst)
          true e (app2 (NumOp o) a b)) end
    | Rel o => if comparable (ordered o) t || eqTy t Real64 then
        Some (Expr boolD false (MapTwo (relRule t t o (compareTy t)) (tree a) (tree b))
          (app2 (CompareBy o (compareTy t)) a b)) else None
    | Both | Either => if eqTy t Boolean then
        Some (Expr dst true (Bin op (tree a) (tree b)) (match known a,known b with
        | Some (Truth u),Some (Truth v) => Some (Truth (match op with Both => u && v | _ => u || v end))
        | _,_ => None end)) else None end else None.
(* Component identities matter at a write. For a test only field names,
   enum identities and the recursive payload shapes are relevant. *)
Fixpoint shape t :=
  match t with
  | Named _ u => shape u
  | Vector u => Vector (shape u)
  | FieldOf i (Named x u) r => FieldOf i (Named x (shape u)) (shape r)
  | _ => eraseWidth t end.
Fixpoint payloadDomain d :=
  match d with D _ t _ cs =>
    let fields := map (fun p => (fst p,payloadDomain (snd p))) cs in
    match t,fields with
    | Vector _,[(_,u)] => arrayD u
    | FieldOf _ _ _,_ | EmptyRecord,_ => recordD fields
    | _,_ => simple (eraseWidth t) end end.
Fixpoint checkItems (p:check) xs :=
  match xs with [] => Some true | v::tail =>
    match p v with Some true => checkItems p tail | b => b end end.
Fixpoint checkFields (ps:list check) (xs:list (nat*datum)) :=
  match ps,xs with
  | [],[] => Some true
  | p::more,(_,x)::rest => match p x with
      | Some true => checkFields more rest | b => b end
  | _,_ => Some false end.
Fixpoint validation d : check :=
  match d with D _ t _ cs =>
    let ps := map (fun p => validation (snd p)) cs in
    let pieces := fun v => match t,ps,v with
      | Vector _,[p],Array xs => checkItems p xs
      | FieldOf _ _ _,_,RecordData xs => checkFields ps xs
      | _,_,_ => Some true end in
    Sets.inter pieces (predicate (asSet d)) end.
Definition membership a d :=
  let src := payload a in let t := kind (label src) in
  if eqTy (shape t) (shape (kind d)) then
    let test := validation d in
    let? fact := match known src with
      | Some v => let? b := test v in Some (Some (Truth b))
      | None => Some None end in
    Some (Expr boolD false (MapOne (memberRule t test) (tree src)) fact) else None.
