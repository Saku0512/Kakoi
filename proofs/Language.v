(* Named calls and structured expressions before stack compilation.
   Local names have lexical addresses. A list of arguments is a separate
   syntax category, so the compiler never takes pre-evaluated arguments. *)
From Coq Require Import List Bool Arith ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime FamilyCheck Actions Calls.
Import ListNotations.
Set Implicit Arguments.

Inductive expression :=
| Literal (v : datum)
| ReadVar (x : nat) | ViewVar (x:nat) | TransferVar (x : nat)
| Selected (x : nat) (index : expression)
| Apply (op : unary) (arg : expression)
| Combine (op : pairOp) (left right : expression)
| Choose (guard yes no : expression)
| CallNamed (name : nat) (actuals : arguments)
| RandomRepair (test:Sets.pred datum) (g:nat -> datum) (candidate:expression)
| GenerateValue (g : nat -> datum)
| Draw (values : list datum) | Odds (t : Chance.tree)
| Decorated (rs : list request) (arg : expression)
| Observed (arg : expression)
| RoutePending (rs : list row) (rules : nat -> list request) (e : expression)
| EnterFamily (rs : list row) (test : Z -> bool) (rules : nat -> list request)
              (arg : expression)
| FamilyUpdate (rs : list row) (test : Z -> bool) (rules : nat -> list request)
               (minus : bool) (base offset : expression)
with arguments :=
| NoArgs
| More (first : expression) (rest : arguments).
(* A write reserves its destination across the entire candidate, including
   nested calls. This conservative check also visits skipped branches. *)
Fixpoint transfers e : list nat :=
  match e with
  | TransferVar x => [x]
  | RandomRepair _ _ a | Selected _ a | Apply _ a | Decorated _ a | Observed a
  | RoutePending _ _ a | EnterFamily _ _ _ a => transfers a
  | Combine _ a b | FamilyUpdate _ _ _ _ a b => transfers a ++ transfers b
  | Choose g y n => transfers g ++ transfers y ++ transfers n
  | CallNamed _ es => argumentTransfers es
  | _ => [] end
with argumentTransfers es :=
  match es with
  | NoArgs => []
  | More a rest => transfers a ++ argumentTransfers rest end.
Inductive statement :=
| Result (value : expression)
| PutWith (x : nat) (limits : list request) (rhs : expression)
| ResolveWrite (x:nat) (e:expression) (p:Sets.pred datum) (op:unary)
| Kill (x : nat)
| Eval (e : expression)
| Display (render:formatter) (es : arguments)
| Sequence (a b : statement)
| Branch (e : expression) (yes no : statement)
| MemberGuard (x : nat) (p : Sets.pred datum) (yes no : statement)
| LeaveScope (n:nat)
| Deferred (f : unit -> statement)
| Skip.
Definition Print := Display unformatted.
Definition Put x e := PutWith x [] e.
Definition foreach (xs : list datum) (body : datum -> statement) :=
  fold_right (fun v tail => Sequence (body v) tail) Skip xs.
Definition conjunction x y := Choose x y (Literal (Truth false)).
Definition disjunction x y := Choose x (Literal (Truth true)) y.
Record definition := Function {
  name : nat ; inputs : list sort ; output : sort ;
  declarationsOf : declarations ; implementation : statement
}.
Definition module := list definition.
Definition names (M : module) := map name M.
Fixpoint locate x (ns : list nat) :=
  match ns with
  | [] => None
  | y::rest => if Nat.eqb x y then Some 0 else option_map S (locate x rest) end.
Definition address M x :=
  match locate x (names M) with Some i => i | None => length M end.
Lemma located M x i :
  locate x (names M) = Some i -> exists f, nth_error M i = Some f /\ name f = x.
Proof.
  revert i. induction M as [|f M IH]; cbn; intros i H; [discriminate|].
  destruct (Nat.eqb x (name f)) eqn:E.
  - inversion H; subst. exists f. split; [reflexivity|now apply Nat.eqb_eq in E].
  - fold (names M) in H. destruct (locate x (names M)) eqn:L; inversion H; subst.
    apply IH. reflexivity.
Qed.

Fixpoint arity es := match es with NoArgs => 0 | More _ rest => S (arity rest) end.
(* Source operations consume outstanding reads before evaluation
   continues to the next operand. A constructor can still move its input. *)
Definition observeIf (b : bool) k := if b then Do ObserveTop k else k.
Definition readsUnary u :=
  match u with Minus | Not | Matches _ | Member _ => true | _ => false end.
Definition readsLeft op :=
  match op with ComputeBy _ | NumOp _ | Compare _ | CompareBy _ _ => true | _ => false end.
Definition readsRight op :=
  match op with Cons | PrependField _ => false | _ => true end.
(* A selection may itself be a receiver. An explicit Observed node at
   the end of the path performs the single user observation. *)
Definition readsResult (_:pairOp) := false.
Lemma observeIf_checked P D R K A s k b :
  checks P D R K (A::s) k -> checks P D R K (A::s) (observeIf b k).
Proof.
  intro T. destruct b; [eapply Operation;[apply See|exact T]|exact T].
Qed.
Fixpoint emit M e k :=
  match e with
  | Literal v => Do (Push v) k
  | ReadVar x => Do (Peek x) k
  | ViewVar x => Do (Borrow x) k
  | TransferVar x => Do (Take x) k
  | Selected x i =>
    Do (CheckReceiver x) (emit M i (Do ObserveTop (Do (IndexAt x) k)))
  | Apply op a => emit M a (observeIf (readsUnary op) (Do (Unary op) k))
  | Combine op a b => emit M a (observeIf (readsLeft op)
      (emit M b (observeIf (readsRight op)
        (Do (Binary op) (observeIf (readsResult op) k)))))
  | Choose g a b => emit M g (Do ObserveTop (If (emit M a k) (emit M b k)))
  | CallNamed f es => emitArgs M es (Invoke (address M f) (arity es) k)
  | RandomRepair test g a => emit M a (Do (RandomFix test g) k)
  | GenerateValue g => Do (Generate g) k
  | Draw xs => Do (Sample xs) k
  | Odds t => Do (Probability t) k
  | Decorated rs a => emit M a (Do (Decorate rs) k)
  | Observed a => emit M a (Do ObserveTop k)
  | RoutePending rs rules a => emit M a (Do (ChangeTag rs (fun _ => true) rules) k)
  | EnterFamily rs test rules a => emit M a (Do (FirstTag rs test rules) k)
  | FamilyUpdate rs test rules sub a b =>
    emit M a (Do ObserveTop (emit M b (Do ObserveTop
      (Do (OffsetTag sub) (Do (ChangeTag rs test rules) k)))))
  end
with emitArgs M es k :=
  match es with NoArgs => k | More a rest => emit M a (emitArgs M rest k) end.

Fixpoint observeArgs es :=
  match es with
  | NoArgs => NoArgs
  | More a rest => More (Observed a) (observeArgs rest) end.
Lemma observe_arity es : arity (observeArgs es) = arity es.
Proof. induction es; cbn; auto. Qed.

Fixpoint emitStmt M st k :=
  match st with
  | Result e => emit M e Return
  | PutWith x rs e => emit M e (Do (WriteTo x rs) k)
  | ResolveWrite x e p op =>
    emit M e (Do (CheckDeath p) (If (Do Drop (Do (Invalidate x) k))
                                     (Do (Unary op) (Do (WriteTo x []) k))))
  | Kill x => Do (Invalidate x) k
  | Eval e => emit M e (Do Drop k)
  | Display render es => emitArgs M (observeArgs es) (Do (Line render (arity es)) k)
  | Sequence a b => emitStmt M a (emitStmt M b k)
  | Branch g y n => emit M (Observed g) (If (emitStmt M y k) (emitStmt M n k))
  | MemberGuard x p y n => Guard x p (emitStmt M y k) (emitStmt M n k)
  | LeaveScope n => Do (ReleaseFrom n) k
  | Deferred f => Delay (fun u => emitStmt M (f u) k)
  | Skip => k end.
Definition compileDef M f :=
  Proc (rev (inputs f)) (output f) (declarationsOf f) (emitStmt M (implementation f) Return).
Definition compile M := map (compileDef M) M.

Inductive typed (M : module) :
  context -> expression -> sort -> context -> Prop :=
| Value K v (A : sort) : A v -> typed M K (Literal v) A K
| Lookup K x A : holdsAt K x A -> typed M K (ReadVar x) A K
| ViewLive K x A : holdsAt K x A -> typed M K (ViewVar x) A K
| Move K x A : holdsAt K x A -> typed M K (TransferVar x) A (taken K x)
| Select K x i J A B :
    holdsAt K x A -> ~In x (transfers i) ->
    typed M K i ints J -> holdsAt J x A -> signature2 Index A ints B ->
    typed M K (Selected x i) B J
| Prefix K e A J op B :
    typed M K e A J -> signature1 op A B -> typed M K (Apply op e) B J
| Infix K a b A B C J L op :
    typed M K a A J -> typed M J b B L -> signature2 op A B C ->
    typed M K (Combine op a b) C L
| Test K g J a b A L :
    typed M K g bools J -> typed M J a A L -> typed M J b A L ->
    typed M K (Choose g a b) A L
| Named K x es i f J :
    locate x (names M) = Some i -> nth_error M i = Some f ->
    typedArgs M K es (inputs f) J -> typed M K (CallNamed x es) (output f) J
| RandomCorrection K test g a (A B:sort) J :
    typed M K a A J -> (forall v, A v -> test v = Some true -> B v) ->
    (forall n, B (g n)) -> typed M K (RandomRepair test g a) B J
| GeneratedValue K g (A : sort) : (forall i, A (g i)) -> typed M K (GenerateValue g) A K
| Sampled K xs A : xs <> [] -> Forall A xs -> typed M K (Draw xs) A K
| Counted K t : Chance.total t -> typed M K (Odds t) ratios K
| Activate K rs e A J :
    typed M K e A J -> typed M K (Decorated rs e) A J
| Observe K e A J : typed M K e A J -> typed M K (Observed e) A J
| RouteOrigin K e J rs rules :
    familyOK rs = true -> typed M K e Actions.pending J ->
    typed M K (RoutePending rs rules e) (tagged (router rs (fun _ => true))) J
| Inject K e J rs test rules :
    familyOK rs = true -> typed M K e ints J ->
    typed M K (EnterFamily rs test rules e) (tagged (router rs test)) J
| Update K a b J L rs test rules sub :
    familyOK rs = true -> typed M K a (tagged (router rs test)) J ->
    typed M J b ints L ->
    typed M K (FamilyUpdate rs test rules sub a b) (tagged (router rs test)) L
| Relax (K J L : context) e (A B : sort) :
    typed M K e A J -> (forall v, A v -> B v) -> (forall m, J m -> L m) ->
    typed M K e B L
with typedArgs (M : module) :
  context -> arguments -> list sort -> context -> Prop :=
| No K : typedArgs M K NoArgs [] K
| ConsArg K e A J es ts L :
    typed M K e A J -> typedArgs M J es ts L -> typedArgs M K (More e es) (A::ts) L.
Scheme typed_ind' := Induction for typed Sort Prop
with args_ind' := Induction for typedArgs Sort Prop.
Combined Scheme syntax_ind from typed_ind', args_ind'.

Lemma observation_args M K es ts L :
  typedArgs M K es ts L -> typedArgs M K (observeArgs es) ts L.
Proof.
  induction 1; cbn; [constructor|econstructor; [apply Observe; eassumption|assumption]].
Qed.
Lemma length_actuals M K es ts L :
  typedArgs M K es ts L -> arity es = length ts.
Proof. induction 1; cbn; auto. Qed.
Lemma unchanged ts :
  Forall2 (fun A B : sort => forall v, A v -> B v) ts ts.
Proof. induction ts; auto. Qed.

Theorem compile_expression M D R :
  (forall K e A J, typed M K e A J -> forall s k,
    checks (compile M) D R J (A::s) k -> checks (compile M) D R K s (emit M e k)) /\
  (forall K es ts J, typedArgs M K es ts J -> forall s k,
    checks (compile M) D R J (rev ts ++ s) k ->
    checks (compile M) D R K s (emitArgs M es k)).
Proof.
  apply syntax_ind; intros; cbn [emit emitArgs].
  - eapply Operation; [apply Const; eauto|assumption].
  - eapply Operation; [apply Read; eauto|assumption].
  - eapply Operation; [apply BorrowLive; eauto|assumption].
  - eapply Operation; [apply Transfer; eauto|assumption].
  - eapply Operation; [eapply Receiver;eauto|]. apply H.
    eapply Operation; [apply See|]. eapply Operation; [eapply ReadIndex; eauto|assumption].
  - apply H,observeIf_checked. eapply Operation; [eapply One; eauto|assumption].
  - apply H,observeIf_checked,H0,observeIf_checked.
    eapply Operation; [eapply Two; eauto|apply observeIf_checked;assumption].
  - apply H. eapply Operation; [apply See|]. apply Conditional; auto.
  - apply H. unfold address. rewrite e, (length_actuals t).
    replace (length (inputs f)) with (length (parameters (compileDef M f)))
      by (cbn; now rewrite length_rev).
    eapply Call with (f:=compileDef M f).
    + unfold compile. rewrite nth_error_map,e0. reflexivity.
    + assumption.
  - apply H. eapply Operation;[eapply ReplaceRandom;eassumption|assumption].
  - eapply Operation; [apply Generated; eauto|assumption].
  - eapply Operation; [apply Random; eauto|assumption].
  - eapply Operation; [apply Exact; eauto|assumption].
  - apply H. eapply Operation; [apply LimitsOf|assumption].
  - apply H. eapply Operation; [apply See|assumption].
  - apply H. eapply Operation; [apply Route;eauto|assumption].
  - apply H. eapply Operation; [apply Tag; eauto|assumption].
  - apply H. eapply Operation; [apply See|]. apply H0.
    eapply Operation; [apply See|]. eapply Operation; [apply ArithmeticTag|].
    eapply Operation; [apply Route; eauto|assumption].
  - apply H. eapply Weaken; [eauto|constructor; [eauto|apply unchanged]|assumption].
  - assumption.
  - apply H,H0. cbn in *. rewrite <- app_assoc in H1. exact H1.
Qed.

(* None means there is no path to the continuation. A return can
   discharge any continuation, including an outstanding loop suffix. *)
Inductive flow (M : module) (D : declarations) (R : sort) :
     context -> statement -> option context -> Prop :=
| Exit K e J after :
    typed M K e R J -> flow M D R K (Result e) after
| Assign K x e J rs :
    typed M K e (declared D x) J -> canPut D x J -> ~In x (transfers e) ->
    flow M D R K (PutWith x rs e) (Some (put J x (declared D x)))
| ConditionalWrite K x e (A:sort) test op (J:context) :
    typed M K e A K -> ~In x (transfers e) ->
    holdsAt K x (declared D x) -> mutableAt D x = true -> canPut D x K ->
    signature1 op A (declared D x) ->
    (forall m, killed K x m -> J m) ->
    (forall m, put K x (declared D x) m -> J m) ->
    flow M D R K (ResolveWrite x e test op) (Some J)
| Invalidation K x A :
    holdsAt K x A -> mutableAt D x = true ->
    flow M D R K (Kill x) (Some (killed K x))
| DiscardResult K e A J : typed M K e A J -> flow M D R K (Eval e) (Some J)
| Output K es ts J render : typedArgs M K es ts J ->
    flow M D R K (Display render es) (Some J)
| Chain K a J b after :
    flow M D R K a (Some J) -> flow M D R J b after ->
    flow M D R K (Sequence a b) after
| Split K g J y n after :
    typed M K g bools J -> flow M D R J y after -> flow M D R J n after ->
    flow M D R K (Branch g y n) after
| Refine K x A p y n after :
    holdsAt K x A -> flow M D R (guarded K x p true) y after ->
    flow M D R (guarded K x p false) n after ->
    flow M D R K (MemberGuard x p y n) after
| Leave K n : flow M D R K (LeaveScope n) (Some (released n K))
| Defer K f after : (forall u, flow M D R K (f u) after) -> flow M D R K (Deferred f) after
| Empty K : flow M D R K Skip (Some K)
| Join K a (J L : context) :
    flow M D R K a (Some J) -> (forall m, J m -> L m) ->
    flow M D R K a (Some L).
Lemma finite_loop M D R (T : sort) xs body K :
  Forall T xs ->
  (forall v, T v -> flow M D R K (body v) (Some K)) ->
  flow M D R K (foreach xs body) (Some K).
Proof.
  intros F H. induction F; cbn [foreach fold_right].
  - constructor.
  - eapply Chain; eauto.
Qed.
Theorem compile_statement M D R K a after :
  flow M D R K a after -> forall k,
  (match after with Some J => checks (compile M) D R J [] k | None => True end) ->
  checks (compile M) D R K [] (emitStmt M a k).
Proof.
  intros T. destruct (compile_expression M D R) as [E A].
  induction T; intros k C; cbn [emitStmt].
  - eapply E; [eassumption|apply EndBlock].
  - eapply E; [eassumption|]. eapply Operation; [apply Store; assumption|assumption].
  - eapply E;[eassumption|]. eapply Operation;[apply DeathTest|]. apply Conditional.
    + eapply Operation;[apply Discard|]. eapply Operation;[eapply Die;eauto|].
      eapply Weaken;[eassumption|constructor|exact C].
    + eapply Operation;[apply One;eassumption|]. eapply Operation;[apply Store;assumption|].
      eapply Weaken;[eassumption|constructor|exact C].
  - eapply Operation; [eapply Die; eauto|assumption].
  - eapply E; [eassumption|]. eapply Operation; [apply Discard|assumption].
  - eapply A; [apply observation_args; eassumption|]. rewrite (length_actuals H).
    replace (length ts) with (length (rev ts)) by apply length_rev.
    eapply Operation; [apply Actions.Print|assumption].
  - auto.
  - eapply E; [apply Observe; eassumption|]. apply Conditional; auto.
  - eapply Narrow; eauto.
  - eapply Operation;[apply Release|assumption].
  - apply Delayed. intro u. auto.
  - assumption.
  - apply IHT. eapply Weaken; [eauto|constructor|exact C].
Qed.
Definition wellFormed M :=
  NoDup (names M) /\
  forall f, In f M ->
    parameter_types (declarationsOf f) (rev (inputs f)) /\
    flow M (declarationsOf f) (output f) (entry (rev (inputs f))) (implementation f) None.
Theorem module_links M : wellFormed M -> linked (compile M).
Proof.
  intros [_ T] i f E. unfold compile in E. rewrite nth_error_map in E.
  destruct (nth_error M i) as [d|] eqn:N; inversion E; subst.
  apply nth_error_In in N. destruct (T d N) as [A B]. split; [exact A|].
  exact (compile_statement B Return Logic.I).
Qed.
Definition execute M main w n := run (compile M) n (initial (compile M) (address M main) w).
Theorem source_safety M main w n f :
  wellFormed M -> nth_error M (address M main) = Some f -> inputs f = [] ->
  let a := execute M main w n in
  pc a <> Stuck /\
  (forall v, pc a = Finished v -> output f (content v)) /\
  extends w (shared a).
Proof.
  intros W E Z. apply (@program_safety (compile M) (address M main) (compileDef M f)).
  - apply module_links; assumption.
  - unfold compile. rewrite nth_error_map,E. reflexivity.
  - cbn. now rewrite Z.
Qed.

Theorem assignment_reserves M D R K x rs e after :
  flow M D R K (PutWith x rs e) after -> ~In x (transfers e).
Proof.
  remember (PutWith x rs e) as a. intro H.
  induction H; inversion Heqa; subst; auto.
Qed.
Corollary cannot_vacate_target M D R K x y f rs after :
  ~flow M D R K (PutWith x rs (CallNamed f
    (More y (More (TransferVar x) NoArgs)))) after.
Proof.
  intro E. apply (assignment_reserves E).
  cbn. apply in_or_app. right. now left.
Qed.
Theorem selection_reserves M K x i T J :
  typed M K (Selected x i) T J -> ~In x (transfers i).
Proof.
  remember (Selected x i) as e. intro H.
  induction H; inversion Heqe;subst;auto.
Qed.
Corollary index_cannot_transfer_receiver M K x f T J :
  ~typed M K (Selected x (CallNamed f (More (TransferVar x) NoArgs))) T J.
Proof.
  intro E. apply (selection_reserves E). cbn;now left.
Qed.
