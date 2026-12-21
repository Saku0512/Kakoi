(* Supplemental evidence for closed odds expressions. Replay the pure
   tree only. Never inspect live bindings or disclose protected payloads. *)
From Coq Require Import List String ZArith Bool.
Require Import Kakoi Domains Runtime Actions Spans ModuleCheck Scanning Schema Values
  Models Verdicts Expressions Declarations Formatting Modules Checking.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Inductive leaf := Value (v:datum) | Failed (r:reason) | Unavailable.
Definition path := (list datum * leaf)%type.
Definition outcomeOf (v:option datum) :=
  match v with Some x => Value x | None => Unavailable end.
Definition bindPaths (xs:list path) (f:datum -> list path) :=
  flat_map (fun item =>
    let '(prefix,answer) := item in
    match answer with
    | Value v => map (fun p => (prefix ++ fst p,snd p)) (f v)
    | _ => [item] end) xs.
Definition done v : list path := [([],v)].
Definition drawPaths (xs:list datum) : list path :=
  map (fun v => ([v],Value v)) xs.
Definition evalBinary op x y :=
  match op,y with
  | Math Div,Int Z0 | Math Rem,Int Z0 => Failed ZeroDivisor
  | _,_ => outcomeOf (applyBin op x y) end.
Fixpoint paths e : list path :=
  match e with
  | Lit _ v | @Witness _ v _ => done (Value v)
  | Forget a => paths a
  | Negate a => bindPaths (paths a) (fun v => done (outcomeOf (resultValue (unaryEval Minus v))))
  | Invert a => bindPaths (paths a) (fun v => done (outcomeOf (resultValue (unaryEval Not v))))
  | MapOne u a => bindPaths (paths a) (fun v => done (outcomeOf (reduce1 u v)))
  | MapTwo u a b => bindPaths (paths a) (fun x =>
      bindPaths (paths b) (fun y => done (outcomeOf (reduce2 u x y))))
  | Bin op a b => bindPaths (paths a) (fun x =>
      match op,x with
      | Both,Truth false | Either,Truth true => done (Value x)
      | _,_ => bindPaths (paths b) (fun y => done (evalBinary op x y)) end)
  | Pick zs => drawPaths (map Int (expandZ zs))
  | @Lottery vs _ _ _ => drawPaths vs
  | _ => done Unavailable end.
Fixpoint firstFault (ps:list path) : option (list datum * reason) :=
  match ps with
  | (_,Value _)::r => firstFault r
  | (p,Failed c)::_ => Some (p,c)
  | _ => None end.
Definition modelNote s d :=
  let? ts := scanFile s in
  match cause d,hasRestrictions ts,target ts d with
  | BadOdds,false,Name "odds"::Mark "{"::body =>
    let n := inputBudget s in
    let? (ds,hs) := Declarations.collect n ts in
    let? (a,r) := projectResult (readExpression n ds hs [] 1 body) in
    match r with
    | Mark "}"::_ => firstFault (paths (tree a))
    | _ => None end
  | _,_,_ => None end.
Definition printedDraw v :=
  match v with Int z => Some (decimalText z)
  | Truth b => Some (if b then "true" else "false") | _ => None end.
Definition noteText s d :=
  let? (vs,r) := modelNote s d in
  let? values := traverse printedDraw vs in
  Some (" draws [" ++ String.concat ", " values ++ "] " ++ stableCode r)%string.
Definition diagnose03 s :=
  let result := checkProgram s in
  let text := render03 result in
  match result with
  | Refused d _ => match noteText s d with Some note => (text ++ note)%string | None => text end
  | _ => text end.

Definition succeeded p := exists v, snd (p:path) = Value v.
Theorem fault_order ps vs c :
  firstFault ps = Some (vs,c) <->
  exists before after, ps = before ++ (vs,Failed c)::after /\ Forall succeeded before.
Proof.
  split.
  - induction ps as [|[p [v|r|]] ps IH];cbn [firstFault];try discriminate.
    + intro H. apply IH in H as [l [t [-> L]]]. exists ((p,Value v)::l),t.
      split;[reflexivity|constructor;[exists v;reflexivity|auto]].
    + inversion 1;subst. exists [],ps. split;constructor.
  - intros [l [t [-> L]]]. induction L as [|[p leaf] l [x E] _ IH].
    + reflexivity.
    + cbn in E. subst. exact IH.
Qed.
Theorem no_protected_note s d ts : scanFile s = Some ts ->
  hasRestrictions ts = true -> modelNote s d = None.
Proof. intros H R. unfold modelNote. rewrite H. rewrite R. destruct (cause d);reflexivity. Qed.
