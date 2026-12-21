From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.
Require Export Models.
(* Restricted helper bodies are closed before predicate or odds evaluation.
   The caller's ordinary code continues to invoke the original definition.
   Calls are compiled by dependency depth, independently of argument values. *)
Definition expander := nat -> list term -> option term.
Fixpoint inline (expand:expander) (arg:nat -> option term) e : option term :=
  let visit := inline expand arg in
  match e with
  | Get i | GetView i => arg i
  | Negate a => option_map Negate (visit a)
  | Invert a => option_map Invert (visit a)
  | Forget a => option_map Forget (visit a)
  | MapOne u a => option_map (MapOne u) (visit a)
  | Bin o a b => let? x := visit a in let? y := visit b in Some (Bin o x y)
  | MapTwo o a b => let? x := visit a in let? y := visit b in Some (MapTwo o x y)
  | Invoke id args => let? xs := inlineArgs expand arg args in expand id xs
  | _ => Some e end
with inlineArgs expand arg es : option (list term) :=
  match es with
  | Nil => Some []
  | Arg a rest => let? x := inline expand arg a in let? xs := inlineArgs expand arg rest in Some (x::xs)
  end.
Definition helperFrame (ps:fields) :=
  map (fun p => (fst (snd p),Local (fst p) (snd (snd p)) false None))
      (List.combine (seq 0 (List.length ps)) ps).
(* None reports an evaluation error, Some None falls through, and a
   returned value bypasses every remaining statement and iteration. *)
Definition outcome := option (option datum).
Definition pureBlock := modelEnv -> outcome.
Definition sequencePure (f g:pureBlock) : pureBlock := fun env =>
  match f env with Some None => g env | answer => answer end.
Definition bindPure (env:modelEnv) i v : modelEnv :=
  fun j => if Nat.eqb i j then Some v else env j.
Definition evaluatePure (expand:expander) a : option (modelEnv -> option datum) :=
  let? e := inline expand (fun i => Some (Get i)) (tree a) in
  if pureTerm (fun _ => true) false e then
    Some (fun env => match model env e [] with
          | Some [(v,_,_)] => Some v | _ => None end)
  else None.
Fixpoint visitRanks (n:positive) (item:Z -> outcome) (i:Z) : outcome :=
  match n with
  | xH => item i
  | xO m => match visitRanks m item i with
    | Some None => visitRanks m item (i+Zpos m)%Z | r => r end
  | xI m => match visitRanks m item i with
    | Some None => match visitRanks m item (i+Zpos m)%Z with
      | Some None => item (i+2*Zpos m)%Z | r => r end
    | r => r end end.
Definition visitPure domain i (body:pureBlock) : pureBlock := fun env =>
  match count domain with
  | Zpos n => visitRanks n (fun j => body (bindPure env i (atRank domain j))) 0%Z
  | _ => Some None end.
Definition pureWalker := scopes -> nat -> tokens -> option pureBlock.
Fixpoint pureBranch depth (parse:scopes -> reader expr) expand (walk:pureWalker) env next ts
    : option (pureBlock*tokens) :=
  match depth with
  | 0 => None
  | S k =>
    let? start := mark "(" ts in let? (guard,r) := parse env start in
    let? more := mark ")" r in let? test := evaluatePure expand guard in
    let? (yes,rest) := blockTokens more in
    let? take := walk ([]::env) next yes in
    let? (skip,tail) := match rest with
      | Name "else"::Name "if"::xs => pureBranch k parse expand walk env next xs
      | Name "else"::xs => let? (no,r) := blockTokens xs in
          let? branch := walk ([]::env) next no in Some (branch,r)
      | _ => Some ((fun _ => Some None),rest) end in
    if eqTy (kind (label guard)) Boolean then
      Some ((fun input => match test input with
        | Some (Truth true) => take input | Some (Truth false) => skip input
        | _ => None end),tail)
    else None end.
Fixpoint pureBody depth ds (parse:scopes -> reader expr) expand out : pureWalker :=
  fun env next ts =>
  match depth,env,ts with
  | _,_,[] => Some (fun _ => Some None)
  | S k,frame::outer,_ =>
    let walk := pureBody k ds parse expand out in
    match ts with
    | Name "return"::xs =>
      let? (a,r) := parse env xs in let? tail := mark ";" r in
      let? v := finalizeAt out a in let? run := evaluatePure expand v in
      let? _ := walk env next tail in
      Some (fun input => option_map (@Some datum) (run input))
    | Name "let"::Name x::xs =>
      let? (dst,r) := match xs with
        | Mark ":"::more => let? (d,rest) := readType ds more in Some (Some d,rest)
        | _ => Some (None,xs) end in
      let? start := mark "=" r in let? (a,rest) := parse env start in
      let? tail := mark ";" rest in
      let? v := match dst with Some t => finalizeAt t a | None => inferItem a end in
      if absent frame x then
        let? run := evaluatePure expand v in
        let? cont := walk (((x,Local next (label v) false (known v))::frame)::outer) (S next) tail in
        Some (fun input => let? w := run input in cont (bindPure input next w))
      else None
    | Name "if"::xs =>
      let? (branch,tail) := pureBranch depth parse expand walk env next xs in
      let? cont := walk env next tail in Some (sequencePure branch cont)
    | Name "for"::Mark "("::Name x::Name "in"::xs =>
      let? (d,more) := readType ds xs in let? domain := enumSeries d in
      let? r := mark ")" more in let? (inside,tail) := blockTokens r in
      match limits (info d) with
      | [] => let? body := walk ([(x,Local next d false None)]::env) (S next) inside in
              let? cont := walk env next tail in Some (sequencePure (visitPure domain next body) cont)
      | _ => None end
    | _ => None end
  | _,_,_ => None end.
(* Pack argument expressions in evaluation order. Each is evaluated exactly
   once on a path, including an unused argument or a draw used twice. *)
Definition invokePure (body:pureBlock) t v :=
  match v with
  | RecordData xs =>
    match body (fun i => option_map snd (nth_error xs i)) with
    | Some (Some w) => if inhabits t w then ok w else fail PredicateFailed
    | _ => fail PredicateFailed end
  | _ => fail PredicateFailed end.
Lemma invokePure_safe body t v : safe (meaning t) (invokePure body t v).
Proof.
  destruct v;try exact Logic.I. unfold invokePure.
  destruct (body _) as [[w|]|];try exact Logic.I.
  destruct (inhabits t w) eqn:H;[apply inhabits_ok;assumption|exact Logic.I].
Qed.
Definition helperOp args out body :=
  @project args out (invokePure body out) (fun v _ => invokePure_safe body out v).
Fixpoint unfoldHelper fuel ds (fs:headers) (parse:scopes->reader expr) : expander :=
  fun id args =>
  match fuel with
  | 0 => None
  | S k =>
    let? (_,h) := find (fun p => Nat.eqb (numberOf (snd p)) id) fs in
    let ps := formals h in
    if Nat.eqb (List.length args) (List.length ps) then
      let? body := pureBody (S (List.length (sourceBody h))) ds parse
        (unfoldHelper k ds fs parse) (returns h) [helperFrame ps] (List.length ps) (sourceBody h) in
      let vs := map (fun p => Expr (snd (fst p)) false (snd p) None) (List.combine ps args) in
      let? packet := makeFields 0 ps vs in
      Some (MapOne (helperOp (shapeFields 0 ps) (kind (returns h)) body) packet)
    else None end.
Definition pureCalls ds fs (parse:scopes->reader expr) env ts :=
  let? (a,r) := parse env ts in
  let? e := inline (unfoldHelper (List.length fs) ds fs parse) (fun i => Some (Get i)) (tree a) in
  Some (Expr (label a) (pending a) e (known a),r).
