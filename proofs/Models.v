From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Aggregates.
(* Enumerate positive-mass paths. The dynamic read budget belongs to one
   path. A failed branch invalidates the entire calculation. *)
Definition budgets := list (nat*nat).
Definition dist A := option (list (A*budgets*Qc)).
Definition single {A} (v:A) (s:budgets) : dist A := Some [(v,s,1%Qc)].
Definition lift {A} (v:option A) s : dist A := let? x := v in single x s.
Definition chain {A B} (xs:dist A) (f:A -> budgets -> dist B) : dist B :=
  let? vs := xs in
  let? rows := traverse (fun p =>
    let? ys := f (fst (fst p)) (snd (fst p)) in
    Some (map (fun y => (fst y,Qcmult (snd p) (snd y))) ys)) vs in
  Some (List.concat rows).
Definition chances (vs:list datum) (s:budgets) : dist datum :=
  match vs with [] => None | _ =>
    let m := Q2Qc (1 # Pos.of_nat (List.length vs)) in
    Some (map (fun v => (v,s,m)) vs) end.
Fixpoint spend i (s:budgets) :=
  match s with
  | [] => Some []
  | (j,k)::tail => if Nat.eqb i j then
      match k with 0 => None | S n => Some ((j,n)::tail) end
    else option_map (cons (j,k)) (spend i tail) end.
Definition modelEnv := nat -> option datum.
Definition nonTimed rs := forallb (fun r => match Runtime.kind r with
  | Duration => false | _ => true end) rs.
Definition reduce1 u v :=
  match build1 u (Literal v) with
  | Literal x | Observed (Literal x) => Some x
  | Apply op (Literal x) => resultValue (unaryEval op x)
  | Decorated rs (Literal x) => if nonTimed rs then Some x else None
  | _ => None end.
Definition reduce2 b x y :=
  match build2 b (Literal x) (Literal y) with
  | Combine op (Literal u) (Literal v) => resultValue (pairEval op u v)
  | _ => None end.
Definition applyBin op x y :=
  match op with
  | Math o => resultValue (pairEval (NumOp o) x y)
  | Rel o => resultValue (pairEval (Compare o) x y)
  | _ => match x,y with
    | Truth a,Truth b => Some (Truth (match op with Both => a && b | _ => a || b end))
    | _,_ => None end end.
Fixpoint model (env:modelEnv) e (s:budgets) : dist datum :=
  let run := model env in
  match e with
  | Lit _ v | @Witness _ v _ => single v s
  | Get i | GetView i => let? b := spend i s in lift (env i) b
  | Forget a => run a s
  | Negate a => chain (run a s) (fun v => lift (resultValue (unaryEval Minus v)))
  | Invert a => chain (run a s) (fun v => lift (resultValue (unaryEval Not v)))
  | Bin op a b => chain (run a s) (fun x h =>
      match op,x with
      | Both,Truth false | Either,Truth true => single x h
      | _,_ => chain (run b h) (fun y => lift (applyBin op x y)) end)
  | MapOne u a => chain (run a s) (fun v => lift (reduce1 u v))
  | MapTwo o a b => chain (run a s) (fun x h => chain (run b h) (fun y => lift (reduce2 o x y)))
  | Pick zs => chances (map Int (expandZ zs)) s
  | @Lottery xs _ _ _ => chances xs s
  | _ => None end.
Fixpoint pureTerm (allowed:nat->bool) draws e :=
  match e with
  | Lit _ _ | @Witness _ _ _ => true
  | Get i | GetView i => allowed i
  | Forget a | Negate a | Invert a => pureTerm allowed draws a
  | MapOne u a => pureTerm allowed draws a && match build1 u (Literal Unit) with
    | RandomRepair _ _ _ => false | Decorated rs _ => draws && nonTimed rs | _ => true end
  | Bin _ a b | MapTwo _ a b => pureTerm allowed draws a && pureTerm allowed draws b
  | Pick _ | @Lottery _ _ _ _ => draws
  | _ => false end.
Definition deterministic e v :=
  match model (fun i => if Nat.eqb i 0 then Some v else None) e [] with
  | Some [(w,_,_)] => Some w | _ => None end.
Definition captured (env:scopes) i :=
  let? p := find (fun p => Nat.eqb i (index (snd p))) (List.concat env) in
  let l := snd p in
  if mutable l then None else match limits (info (localType l)) with [] => fact l | _ => None end.
Definition readCount (i:nat) rs := flat_map (fun r => match Runtime.kind r with
  | ReadLimit => [(i,amount r)] | _ => [] end) rs.
Definition permittedIndex env first last i :=
  ((first <=? i) && (i <? last)) || match captured env i with Some _ => true | _ => false end.
Fixpoint letPaths (env:modelEnv) (bs:list (nat*expr)) e s : dist datum :=
  match bs with
  | [] => model env e s
  | (i,a)::rest => chain (model env (tree a) s) (fun v b =>
      letPaths (fun j => if Nat.eqb i j then Some v else env j) rest e
        (readCount i (limits (info (label a))) ++ b)) end.
Definition eventMass (p:datum*budgets*Qc) :=
  match fst (fst p) with Truth true => Some (snd p) | Truth false => Some 0%Qc | _ => None end.
Definition exactOdds env bs e :=
  let? results := letPaths (captured env) bs e [] in
  let? masses := traverse eventMass results in
  let p := fold_right Qcplus 0%Qc masses in
  if Qeq_bool (fold_right Qcplus 0%Qc (map snd results)) 1 then Some p else None.
Theorem certified_mass env bs e p : exactOdds env bs e = Some p ->
  exists xs ms, letPaths (captured env) bs e [] = Some xs /\ traverse eventMass xs = Some ms /\
  (fold_right Qcplus 0%Qc (map snd xs) == 1)%Q /\ p = fold_right Qcplus 0%Qc ms.
Proof.
  unfold exactOdds. destruct letPaths as [xs|];try discriminate.
  destruct (traverse eventMass xs) as [ms|] eqn:F;try discriminate. destruct (Qeq_bool _ _) eqn:E;inversion 1;subst.
  exists xs,ms. split;[reflexivity|]. split;[exact F|]. split;[|reflexivity]. now apply Qeq_bool_eq.
Qed.
