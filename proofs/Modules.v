(* A scope maps source names to lexical addresses. Local slots are unique
   even across disjoint branches. A fragment's continuation is used only
   on paths that fall through, so a return exits nested loops as well. *)
From Coq Require Import List Bool String Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings ModuleCheck SourceTypes Expressions.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition layout := list (ty*bool).
Record fragment := Frag {
  allocated : layout; falls : bool; emit : body -> body }.
Definition empty d := Frag d true (fun k => k).
Definition followed f g :=
  Frag (allocated g) (falls f && falls g) (fun k => emit f (emit g k)).
Definition walker := scopes -> layout -> tokens -> option fragment.
Definition parameterScope (ps : fields) :=
  map (fun p => (fst (snd p), Local (fst p) (snd (snd p)) false None))
      (List.combine (seq 0 (List.length ps)) ps).
Definition bindLocal env d x mut v :=
  match env with
  | [] => None
  | frame::outer =>
    if absent frame x && noVoid v then
      let i := List.length d in
      let l := Local i (label v) mut (if mut then None else known v) in
      Some (Frag (d++[(kind (label v),mut)]) true (StoreIn i (tree v)),
            ((x,l)::frame)::outer)
    else None end.
Definition bindSource ds parse env d x mut ts :=
  let? (annotation,r) :=
    match ts with
    | Mark ":"::more => let? (t,rest) := readType ds more in Some (Some t,rest)
    | _ => Some (None,ts) end in
  let? rhs := mark "=" r in
  let? (a,tail) := parse rhs in
  let? after := mark ";" tail in
  let? v := match annotation with Some t => finalizeAt t a | _ => observe a end in
  let? (f,next) := bindLocal env d x mut v in Some (f,next,after).
Definition assignSource (parse : reader expr) env d x op ts :=
  let? l := local env x in
  if mutable l then
    let? (a,tail) := parse ts in let? after := mark ";" tail in
    let? candidate := match op with
      | "=" => Some a | "+=" => infix (Math Add) (variable l) a
      | "-=" => infix (Math Sub) (variable l) a
      | _ => None end in
    let? v := finalizeAt (localType l) candidate in
    Some (Frag d true (StoreIn (index l) (tree v)),env,after)
  else None.
Fixpoint printed xs :=
  match xs with
  | [] => Some Nil
  | a::tail => if noVoid a then
      let? v := observe a in let? rest := printed tail in Some (Arg (tree v) rest)
    else None end.
Definition callStatement fuel ds fs parse env d x ts :=
  let? (args,r) := argsAfterOpen fuel parse ts in
  let? tail := mark ";" r in
  if String.eqb x "print" then
    match local env x with
    | Some _ => None
    | _ => let? es := printed args in Some (Frag d true (OutputLine es),env,tail) end
  else let? v := call ds fs env x args in
    Some (Frag d true (Discard (tree v)),env,tail).
Definition returnSource out (parse : reader expr) d ts :=
  match ts,kind out with
  | Mark ";"::tail,Nothing =>
    Some (Frag d false (fun _ => ExitWith (Lit Nothing Unit)),tail)
  | _,Nothing => None
  | _,_ => let? (a,rest) := parse ts in let? tail := mark ";" rest in
    let? v := finalizeAt out a in
    Some (Frag d false (fun _ => ExitWith (tree v)),tail) end.

Fixpoint conditional fuel (parse : reader expr) (walk : walker) env d ts
  : option (fragment*tokens) :=
  match fuel with
  | 0 => None
  | S k =>
    let? start := mark "(" ts in let? (guard,r) := parse start in
    let? more := mark ")" r in
    if sameTy (kind (label guard)) Boolean then
      let? (yes,tail) := blockTokens more in
      let? y := walk ([]::env) d yes in
      let? (n,after) :=
        match tail with
        | Name "else"::Name "if"::rest => conditional k parse walk env (allocated y) rest
        | Name "else"::rest => let? (no,suffix) := blockTokens rest in
          let? g := walk ([]::env) (allocated y) no in Some (g,suffix)
        | _ => Some (empty (allocated y),tail) end in
      Some (Frag (allocated n) (falls y || falls n)
        (fun c => Cond (tree guard) (emit y c) (emit n c)),after)
    else None end.

Fixpoint iterations (walk : walker) env d x t xs zs :=
  match zs with
  | [] => Some (empty d)
  | z::rest =>
    let? (put,inside) := bindLocal ([]::env) d x false (constantD t (Int z)) in
    let? one := walk inside (allocated put) xs in
    let? tail := iterations walk env (allocated one) x t xs rest in
    Some (followed put (followed one tail)) end.
Definition loopSource ds walk env d ts :=
  match ts with
  | Mark "("::Name x::Name "in"::r =>
    let? (t,more) := readType ds r in let? zs := elements t in
    let? rest := mark ")" more in let? (xs,tail) := blockTokens rest in
    if (0 <? List.length zs) && (List.length zs <=? 128) then
      let? body := iterations walk env d x t xs zs in Some (body,env,tail)
    else None
  | _ => None end.
Definition nextStatement fuel ds fs out walk env d ts :=
  let parse := parseExpr fuel ds fs env 1 in
  match ts with
  | Name "return"::r => let? (v,tail) := returnSource out parse d r in Some (v,env,tail)
  | Name "if"::r => let? (v,tail) := conditional fuel parse walk env d r in Some (v,env,tail)
  | Name "for"::r => loopSource ds walk env d r
  | Name "let"::Name x::r => bindSource ds parse env d x false r
  | Name "var"::Name x::r => bindSource ds parse env d x true r
  | Name x::Mark "("::r => callStatement fuel ds fs parse env d x r
  | Name x::Mark op::r => assignSource parse env d x op r
  | _ => None end.
Fixpoint buildBlock fuel ds fs out env d ts : option fragment :=
  match ts,fuel with
  | [],_ => Some (empty d)
  | _,0 => None
  | _,S n =>
    let walk := buildBlock n ds fs out in
    let? (current,after,suffix) := nextStatement fuel ds fs out walk env d ts in
    let? rest := walk after (allocated current) suffix in
    Some (followed current rest) end.
Definition functionOf fuel ds fs h :=
  let inputs := map (fun p => kind (snd p)) (formals h) in
  let result := kind (returns h) in
  let? block := buildBlock fuel ds fs (returns h) [parameterScope (formals h)]
                    (map (fun t => (t,false)) inputs) (sourceBody h) in
  if (negb (falls block)) || (if sameTy result Nothing then true else false) then
    Some (ProcDef (numberOf h) inputs result (skipn (List.length inputs) (allocated block))
           (emit block (ExitWith (Lit Nothing Unit))))
  else None.
Fixpoint functions fuel ds fs (hs : headers) :=
  match hs with
  | [] => Some []
  | (_,h)::tail => let? f := functionOf fuel ds fs h in
      let? more := functions fuel ds fs tail in Some (f::more) end.
Definition resolve fuel ts :=
  let? (ds,fs) := collect fuel [] [] ts in functions fuel ds fs fs.
Definition loadModule depth source :=
  let? ts := recognizeFile depth source in
  let? fs := resolve depth ts in
  if checkModule fs then Some fs else None.
Theorem source_sound depth source fs :
  loadModule depth source = Some fs ->
  (exists ts, recognized source ts /\ resolve depth ts = Some fs) /\ moduleSafe fs.
Proof.
  unfold loadModule. destruct (recognizeFile _ _) eqn:R;[|discriminate].
  destruct (resolve _ _) eqn:E;[|discriminate]. destruct (checkModule _) eqn:W;inversion 1;subst.
  split;[eexists;split;[eapply recognized_file;exact R|exact E]|apply module_sound;assumption].
Qed.
Definition acceptsModule depth source :=
  match loadModule depth source with Some _ => true | _ => false end.
Definition safeSource depth source :=
  exists fs, loadModule depth source = Some fs /\ moduleSafe fs.
Theorem checker_sound depth source : acceptsModule depth source = true -> safeSource depth source.
Proof.
  unfold acceptsModule. destruct (loadModule _ _) eqn:L;[|discriminate].
  intros _. eexists. split;[exact L|exact (proj2 (source_sound depth source L))].
Qed.

(* One entry point for both certified front ends. A successful result
   identifies the very module that the machine will execute. *)
Definition checkedProgram depth source :=
  match Bindings.loadSource depth source with
  | Some f => Some [f]
  | None => option_map (map lower) (loadModule depth source) end.
Definition typeCheck depth source :=
  match checkedProgram depth source with Some _ => true | _ => false end.
Definition safeExecution M :=
  wellFormed M /\
  forall w delays, let a := timed M 0 w delays in
    invariant (compile M) void (pc a) /\ pc a <> Stuck /\
    (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Theorem program_sound depth source M :
  checkedProgram depth source = Some M ->
  (exists ts, recognized source ts) /\ safeExecution M.
Proof.
  unfold checkedProgram. destruct (Bindings.loadSource _ _) as [f|] eqn:F.
  - inversion 1;subst. destruct (Bindings.checked_source depth source F) as [[ts [R _]] S].
    split;[eauto|exact S].
  - destruct (loadModule _ _) as [fs|] eqn:L;inversion 1;subst.
    destruct (source_sound depth source L) as [[ts [R _]] S]. split;[eauto|exact S].
Qed.
Definition fileSafe depth source :=
  exists M, checkedProgram depth source = Some M /\ safeExecution M.
Theorem typecheck_sound depth source : typeCheck depth source = true -> fileSafe depth source.
Proof.
  unfold typeCheck. destruct (checkedProgram _ _) eqn:E;[|discriminate].
  intros _. eexists. split;[exact E|exact (proj2 (program_sound depth source E))].
Qed.

(* Static properties of resolution, independent of the erased stack code. *)
Lemma nested_lookup env x : local ([]::env) x = local env x.
Proof. reflexivity. Qed.
Lemma binding_shadows env d x mut v f next :
  bindLocal env d x mut v = Some (f,next) ->
  local next x = Some (Local (List.length d) (label v) mut (if mut then None else known v)).
Proof.
  destruct env as [|frame rest];[discriminate|].
  unfold bindLocal. destruct (_ && _);inversion 1;subst.
  cbn [local lookup find fst]. unfold lookup at 1. cbn [find fst].
  now rewrite String.eqb_refl.
Qed.
Lemma other_names_preserved env d x mut v f next y :
  bindLocal env d x mut v = Some (f,next) -> x <> y ->
  local next y = local env y.
Proof.
  destruct env as [|frame rest];[discriminate|].
  unfold bindLocal. destruct (_ && _);inversion 1;subst. intro N.
  cbn [local]. unfold lookup. cbn [find fst].
  rewrite (proj2 (String.eqb_neq y x) ltac:(congruence)). reflexivity.
Qed.
Theorem assigned_local_is_mutable parse env d x op ts f after rest :
  assignSource parse env d x op ts = Some (f,after,rest) ->
  after = env /\ exists l, local env x = Some l /\ mutable l = true.
Proof.
  unfold assignSource. destruct (local _ _) as [l|] eqn:L;[|discriminate].
  destruct (mutable l) eqn:M;[|discriminate].
  destruct (parse ts) as [[a tail]|];[|discriminate].
  destruct (mark _ _);[|discriminate].
  destruct (match op with
   | "=" => Some a | "+=" => infix (Math Add) (variable l) a
   | "-=" => infix (Math Sub) (variable l) a | _ => None end);[|discriminate].
  destruct (finalizeAt _ _);inversion 1;subst. split;[reflexivity|exists l;auto].
Qed.
