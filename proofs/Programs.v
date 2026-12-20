(* Resolved expression trees, recursion and independent stack code. *)
From Coq Require Import List Arith Bool Lia.
Require Import Kakoi Domains Effects Paths.
Import ListNotations.
Set Implicit Arguments.

(* None on the outside is an unfinished recursive call at the chosen depth.
   It is neither a checked error nor a successful result. *)
Definition run (A : Type) := option (result A).
Definition nextR {A C} (r : run A) (f : A -> run C) : run C :=
  match r with
  | None => None | Some stuck => Some stuck | Some (fail e) => Some (fail e)
  | Some (ok v) => f v
  end.
Definition supports {A} (P : A -> Prop) (r : run A) :=
  match r with None => True | Some v => safe P v end.
Lemma sequence_safe {A B} (P : A -> Prop) (Q : B -> Prop) (r : run A) f :
  supports P r -> (forall x, P x -> supports Q (f x)) ->
  supports Q (@nextR A B r f).
Proof. destruct r as [[x|e|]|]; cbn; auto. Qed.
Definition output := run (packet * state).
Definition emit (a : access) (r : output) : output :=
  nextR r (fun v => Some (deliver a (fst v) (snd v))).
Lemma emit_safe a K A r : supports (post K A) r -> supports (post K A) (emit a r).
Proof.
  unfold emit. intro H. eapply sequence_safe; [exact H|].
  intros [p s] V. apply deliver_safe. assumption.
Qed.
Definition functions := nat -> packet -> state -> output.
Definition empty : scope := fun _ => None.
Definition parameter A := mark empty 0 A.
Definition frame (s : state) (v : packet) :=
  newSlots s (update (fun _ => None) 0 (Some (Box (raw v) (rights v)))).
Definition restore (s : state) (res : output) : output :=
  nextR res (fun z => let '(p,t) := z in
    if before (now t) (expiry (rights p)) then Some (ret p (newSlots t (slots s)))
    else Some (fail DeadlineReached)).
Definition call (F : functions) f s p :=
  if before (now s) (expiry (rights p)) then F f p s
  else Some (fail DeadlineReached).

Inductive atom :=
| Literal (v : datum) | Local (x : nat) | Remove (x : nat)
| Inspect (m : layout) (ss : list segment) (v : datum)
| Draw (xs : list datum) (l : limits) | Odds (tree : Chance.tree) | Delay (dt : nat).
Inductive operation :=
| Op (u : unary) | Init (x : nat) (l : limits)
| Assign (x : nat) | Invoke (f : nat)
| Evolve (family : Families.family) (origin fuel : nat) (rules : nat -> limits).
Definition argument op :=
  match op with
  | Op (Member _) | Op (Matches _) | Op (Field _) | Op Minus | Op Not => Observe
  | _ => Transfer end.
Definition pairMode op :=
  match op with Cons => Transfer | _ => Observe end.
Inductive term :=
| Leaf (a : atom)
| One (op : operation) (e : term)
| Both (op : pairOp) (l r : term)
| Seq (first second : term)
| Cond (guard yes no : term).
Definition atomic s mode a : answer :=
  match a with
  | Literal v => ret (Box v free) s
  | Local x => load s x mode
  | Remove x => invalidate s x
  | Inspect m ss v => inspect s m ss v
  | Draw xs l => sample s xs l
  | Odds t => exactChance s t
  | Delay dt => ret (Box Unit free) (after s dt)
  end.
Definition perform F op p s :=
  match op with
  | Op u => Some (apply1 s u p)
  | Init x l => Some (fresh s x p l)
  | Assign x => Some (replace s x p)
  | Invoke f => call F f s p
  | Evolve f i fuel rules => Some (evolve s f i fuel rules p)
  end.
Definition decide {A} (p : packet) (s : state) (yes no : run A) :=
  if before (now s) (expiry (rights p)) then
    match raw p with Truth true => yes | Truth false => no | _ => Some stuck end
  else Some (fail DeadlineReached).
Fixpoint evalTerm F mode (e : term) s : output :=
  match e with
  | Leaf a => emit mode (Some (atomic s mode a))
  | One op a =>
    nextR (evalTerm F (argument op) a s)
          (fun z => emit mode (perform F op (fst z) (snd z)))
  | Both op l r =>
    nextR (evalTerm F (pairMode op) l s) (fun z =>
    nextR (evalTerm F (pairMode op) r (snd z)) (fun w =>
       emit mode (Some (apply2 (snd w) op (fst z) (fst w)))))
  | Seq a b =>
    nextR (evalTerm F Observe a s) (fun z => evalTerm F mode b (snd z))
  | Cond g y n =>
    nextR (evalTerm F Observe g s) (fun z =>
      decide (fst z) (snd z) (evalTerm F mode y (snd z)) (evalTerm F mode n (snd z)))
  end.
Definition bodies := nat -> term.
Fixpoint sourceCalls (P : bodies) depth : functions :=
  match depth with
  | 0 => fun _ _ _ => None
  | S d => fun f v s => restore s
      (evalTerm (sourceCalls P d) Transfer (P f) (frame s v))
  end.

(* The typing relation describes the effect of a successful expression
   on accessible locations. Branch continuations share a common output. *)
Record prototype := Proto { input : sort ; outputType : sort }.
Definition table := nat -> prototype.
Definition mutability := nat -> bool.
Inductive atomType (M : mutability) : access -> scope -> atom -> sort -> scope -> Prop :=
| Constant a K v (A : sort) : A v -> atomType M a K (Literal v) A K
| Lookup a K x A : K x = Some A ->
    atomType M a K (Local x) A (match a with Observe => K | Transfer => forget K x end)
| Removal a K x A : K x = Some A -> M x = true ->
    atomType M a K (Remove x) void (forget K x)
| Projection a K m ss v (A B : sort) : projects ss A B -> A v ->
    atomType M a K (Inspect m ss v) B K
| Random a K xs l (A : sort) : xs <> [] -> Forall A xs ->
    atomType M a K (Draw xs l) A K
| Probability a K t : Chance.total t -> atomType M a K (Odds t) ratios K
| Elapse a K dt : atomType M a K (Delay dt) void K.

Inductive opType (M : mutability) (D : table) : scope -> operation -> sort -> sort -> scope -> Prop :=
| Primitive K u A R : signature1 u A R -> opType M D K (Op u) A R K
| Binding K x l A : K x = None -> opType M D K (Init x l) A void (mark K x A)
| Assignment K x A : K x = Some A -> M x = true ->
    opType M D K (Assign x) A void K
| Transition K f i fuel rules : opType M D K (Evolve f i fuel rules) ints (tagged f) K
| Invocation K f : opType M D K (Invoke f) (input (D f)) (outputType (D f)) K.

Inductive typed (M : mutability) (D : table) :
   access -> scope -> term -> sort -> scope -> Prop :=
| TLeaf a K x A J : atomType M a K x A J -> typed M D a K (Leaf x) A J
| TOp a K op e A J R H : typed M D (argument op) K e A J ->
    opType M D J op A R H -> typed M D a K (One op e) R H
| TBoth a K op l r A J B H R :
    typed M D (pairMode op) K l A J -> typed M D (pairMode op) J r B H ->
    signature2 op A B R -> typed M D a K (Both op l r) R H
| TSeq a K e f J R H : typed M D Observe K e void J ->
    typed M D a J f R H -> typed M D a K (Seq e f) R H
| TCond a K g y n J R H : typed M D Observe K g bools J ->
    typed M D a J y R H -> typed M D a J n R H ->
    typed M D a K (Cond g y n) R H
| TWiden a K e A H (R : sort) : typed M D a K e A H ->
    (forall v, A v -> R v) -> typed M D a K e R H
| TRestrict a K e A H J : typed M D a K e A H ->
    (forall x B, J x = Some B -> H x = Some B) -> typed M D a K e A J.

Definition wellLinked M D (P : bodies) :=
  forall f, exists H, typed M D Transfer (parameter (input (D f)))
                         (P f) (outputType (D f)) H.
Definition obeys (F : functions) D :=
  forall f p s K, holds K s -> input (D f) (raw p) ->
     supports (post K (outputType (D f))) (F f p s).

Lemma atom_sound M a K x A J :
  atomType M a K x A J -> forall s, holds K s -> safe (post J A) (atomic s a x).
Proof.
  destruct 1; intros s W; cbn [atomic].
  - split; assumption.
  - apply load_sound; auto.
  - eapply invalidate_sound; eauto.
  - eapply inspect_safe; eauto.
  - apply sample_sound; auto.
  - apply odds_sound; auto.
  - split; [reflexivity|assumption].
Qed.
Lemma op_sound M D K op A R H F : obeys F D ->
  opType M D K op A R H ->
  forall p s, holds K s -> A (raw p) -> supports (post H R) (perform F op p s).
Proof.
  intros U T. destruct T; intros p s W V; cbn [perform supports].
  - eapply unary_sound; eauto.
  - eapply fresh_sound; eauto.
  - eapply replace_sound; eauto.
  - apply evolve_safe; auto.
  - unfold call. destruct (before _ _); [apply U; auto|exact Logic.I].
Qed.


Theorem term_safety M D a K e A J :
  typed M D a K e A J -> forall F, obeys F D ->
  forall s, holds K s -> supports (post J A) (evalTerm F a e s).
Proof.
  induction 1; intros F U s W; cbn [evalTerm].
  - apply emit_safe. eapply atom_sound; eauto.
  - eapply sequence_safe; [apply IHtyped; assumption|].
    intros [p t] [P T]. apply emit_safe. eapply op_sound; eauto.
  - eapply sequence_safe; [apply IHtyped1; assumption|].
    intros [p t] [P T]. eapply sequence_safe; [apply IHtyped2; assumption|].
    intros [q u] [Q V]. apply emit_safe. eapply binary_sound; eauto.
  - eapply sequence_safe; [apply IHtyped1; assumption|].
    intros [p t] [_ T]. apply IHtyped2; auto.
  - eapply sequence_safe; [apply IHtyped1; assumption|].
    intros [p t] [[b E] T]. unfold decide. rewrite E.
    destruct (before _ _); [destruct b; auto|exact Logic.I].
  - specialize (IHtyped F U s W). destruct (evalTerm F a e s) as [[[p t]| |]|];
      cbn in *; auto. destruct IHtyped as [X Y]. split; auto.
  - specialize (IHtyped F U s W). destruct (evalTerm F a e s) as [[[p t]| |]|];
      cbn in *; auto. destruct IHtyped as [X Y]. split; [exact X|].
    intros x B E. apply Y. auto.
Qed.
Lemma frame_valid (A : sort) p s : A (raw p) -> holds (parameter A) (frame s p).
Proof.
  intro V. apply (@installed empty (newSlots s (fun _ => None)) 0 A (Box (raw p) (rights p))); [|exact V].
  unfold holds, empty. intros; discriminate.
Qed.
Lemma restore_valid s K J A r :
  holds K s -> supports (post J A) r -> supports (post K A) (restore s r).
Proof.
  intros W H. destruct r as [[[p t]| |]|]; cbn in *; auto.
  destruct (before _ _); [split; [apply H|exact W]|exact Logic.I].
Qed.
Theorem recursion_safe M D P :
  wellLinked M D P -> forall depth, obeys (sourceCalls P depth) D.
Proof.
  intro L. induction depth; intros f p s K W V; [exact Logic.I|].
  destruct (L f) as [J B]. cbn [sourceCalls].
  eapply restore_valid; [exact W|]. eapply term_safety; [exact B|exact IHdepth|].
  apply frame_valid. exact V.
Qed.

(* Machine instructions act on an explicit operand stack. A program
   counter is the remaining code. The compiler threads its continuation
   through both arms of a branch. *)
Inductive code :=
| Done
| Push (a : access) (x : atom) (tail : code)
| Execute (mode : access) (op : operation) (tail : code)
| Reduce (mode : access) (op : pairOp) (tail : code)
| Drop (tail : code)
| Split (yes no : code).
Definition stack := list packet.
Definition machine := run (stack * state).
Fixpoint execute F (c : code) (vs : stack) s : machine :=
  match c with
  | Done => Some (ok (vs,s))
  | Push a x k => nextR (emit a (Some (atomic s a x))) (fun z => execute F k (fst z::vs) (snd z))
  | Execute mode op k =>
    match vs with
    | p::rest => nextR (emit mode (perform F op p s)) (fun z => execute F k (fst z::rest) (snd z))
    | _ => Some stuck end
  | Reduce mode op k =>
    match vs with
    | q::p::rest => nextR (emit mode (Some (apply2 s op p q)))
                   (fun z => execute F k (fst z::rest) (snd z))
    | _ => Some stuck end
  | Drop k => match vs with _::rest => execute F k rest s | _ => Some stuck end
  | Split y n =>
    match vs with
    | p::rest => decide p s (execute F y rest s) (execute F n rest s)
    | _ => Some stuck end
  end.
Fixpoint compile a e k :=
  match e with
  | Leaf x => Push a x k
  | One op x => compile (argument op) x (Execute a op k)
  | Both op x y => compile (pairMode op) x (compile (pairMode op) y (Reduce a op k))
  | Seq x y => compile Observe x (Drop (compile a y k))
  | Cond g y n => compile Observe g (Split (compile a y k) (compile a n k))
  end.
Definition popResult (r : machine) : output :=
  nextR r (fun z => match fst z with
    | [p] => Some (ok (p,snd z)) | _ => Some stuck end).
Definition compileBodies (P : bodies) f := compile Transfer (P f) Done.
Fixpoint compiledCalls (B : nat -> code) depth : functions :=
  match depth with
  | 0 => fun _ _ _ => None
  | S d => fun f v s => restore s
      (popResult (execute (compiledCalls B d) (B f) [] (frame s v)))
  end.

Lemma chain {A B C} (r : run A) (f : A -> run B) (g : B -> run C) :
  nextR (nextR r f) g = nextR r (fun x => nextR (f x) g).
Proof. destruct r as [[x|e|]|]; reflexivity. Qed.
Lemma lift_equal {A B} (r : run A) (f g : A -> run B) :
  (forall x, f x = g x) -> nextR r f = nextR r g.
Proof. destruct r as [[x|e|]|]; cbn; auto. Qed.
Theorem compile_continuation F e :
  forall a k vs s, execute F (compile a e k) vs s =
    nextR (evalTerm F a e s) (fun z => execute F k (fst z::vs) (snd z)).
Proof.
  induction e; intros mode k vs s; cbn [compile evalTerm execute].
  - reflexivity.
  - rewrite IHe, chain. reflexivity.
  - rewrite IHe1, chain. apply lift_equal. intro z. rewrite IHe2, chain. reflexivity.
  - rewrite IHe1, chain. apply lift_equal. intro z. cbn [execute]. apply IHe2.
  - rewrite IHe1, chain. apply lift_equal. intro z. cbn [execute].
    rewrite IHe2, IHe3. unfold decide.
    destruct (before _ _); [destruct (raw (fst z)); try reflexivity|reflexivity].
    destruct b; reflexivity.
Qed.
Corollary closed_code F e a s :
  popResult (execute F (compile a e Done) [] s) = evalTerm F a e s.
Proof.
  rewrite compile_continuation. unfold popResult. rewrite chain.
  destruct (evalTerm F a e s) as [[[p t]| |]|]; reflexivity.
Qed.


Lemma eval_pointwise F G :
  (forall f p s, F f p s = G f p s) -> forall e a s,
    evalTerm F a e s = evalTerm G a e s.
Proof.
  intro E. induction e; intros mode s; cbn [evalTerm]; auto.
  - rewrite IHe. apply lift_equal. intros [p t]. destruct op; try reflexivity.
    unfold perform, call. rewrite E. reflexivity.
  - rewrite IHe1. apply lift_equal. intros [p t]. rewrite IHe2. reflexivity.
  - rewrite IHe1. apply lift_equal. intros [p t]. rewrite IHe2. reflexivity.
  - rewrite IHe1. apply lift_equal. intros [p t]. rewrite IHe2,IHe3. reflexivity.
Qed.
Theorem calls_agree P d : forall f p s,
  compiledCalls (compileBodies P) d f p s = sourceCalls P d f p s.
Proof.
  induction d; intros; [reflexivity|].
  cbn [compiledCalls sourceCalls]. unfold compileBodies.
  rewrite closed_code. rewrite (eval_pointwise _ _ IHd). reflexivity.
Qed.
Definition target P d e s :=
  popResult (execute (compiledCalls (compileBodies P) d)
                      (compile Transfer e Done) [] s).
Theorem compiler_correct P d e s :
  target P d e s = evalTerm (sourceCalls P d) Transfer e s.
Proof. unfold target. rewrite closed_code. apply eval_pointwise. apply calls_agree. Qed.
Theorem compiled_safety M D P K e A J s :
  wellLinked M D P -> typed M D Transfer K e A J -> holds K s ->
  forall depth,
    supports (post J A) (target P depth e s) /\
    target P depth e s <> Some stuck.
Proof.
  intros L T W d. rewrite compiler_correct.
  pose proof (term_safety T (recursion_safe L d) W) as R.
  split; [exact R|]. intro E. rewrite E in R. exact R.
Qed.
Corollary successful_result M D P K e A J s depth p t :
  wellLinked M D P -> typed M D Transfer K e A J -> holds K s ->
  target P depth e s = Some (ok (p,t)) ->
  A (raw p) /\ holds J t.
Proof.
  intros L T W E. destruct (compiled_safety L T W depth) as [R _].
  rewrite E in R. exact R.
Qed.


(* Finite observations agree as call-depth fuel increases. *)
Definition extends {A} (r u : run A) := forall v, r = Some v -> u = Some v.
Lemma same {A} (r : run A) : extends r r.
Proof. firstorder. Qed.
Lemma more_bind {A B} (r t : run A) (f g : A -> run B) :
  extends r t -> (forall v, extends (f v) (g v)) ->
  extends (nextR r f) (nextR t g).
Proof.
  intros H E. destruct r as [a|]; [|intros ? N; discriminate].
  rewrite (H a eq_refl). destruct a; cbn; auto using same.
Qed.
Lemma more_expr F G :
  (forall f p s, extends (F f p s) (G f p s)) ->
  forall e a s, extends (evalTerm F a e s) (evalTerm G a e s).
Proof.
  intro H. induction e; intros mode s; cbn [evalTerm]; [apply same|..].
  - apply more_bind; [apply IHe|]. intro z. unfold emit. apply more_bind; [|intro; apply same].
    destruct op; try apply same. unfold perform, call. destruct (before _ _); auto using same.
  - apply more_bind; [apply IHe1|]. intro z. apply more_bind; [apply IHe2|]. intro; apply same.
  - apply more_bind; [apply IHe1|]. intro z. apply IHe2.
  - apply more_bind; [apply IHe1|]. intro z. unfold decide.
    destruct (before _ _); [destruct (raw (fst z)); try apply same|apply same].
    destruct b; auto.
Qed.
Lemma more_calls P d d' : d <= d' -> forall f p s,
  extends (sourceCalls P d f p s) (sourceCalls P d' f p s).
Proof.
  revert d'. induction d; intros d' N f p s; [intros ? E; discriminate|].
  destruct d'; [lia|]. cbn [sourceCalls restore].
  unfold restore. apply more_bind; [|intro; apply same].
  apply more_expr, IHd. lia.
Qed.
Theorem stable P d d' e s : d <= d' ->
  extends (target P d e s) (target P d' e s).
Proof. intro H. rewrite !compiler_correct. apply more_expr, more_calls. exact H. Qed.
Definition evaluates P e s out := exists d, target P d e s = Some out.
Theorem unique_outcome P e s u v :
  evaluates P e s u -> evaluates P e s v -> u = v.
Proof.
  intros [d E] [d' F]. destruct (le_ge_dec d d') as [A|A].
  - pose proof (stable P e s A E). congruence.
  - pose proof (stable P e s A F). congruence.
Qed.
Theorem unbounded_safety M D P K e A J s outcome :
  wellLinked M D P -> typed M D Transfer K e A J -> holds K s ->
  evaluates P e s outcome -> safe (post J A) outcome /\ outcome <> stuck.
Proof.
  intros L T W [d H]. destruct (compiled_safety L T W d) as [B C].
  rewrite H in B,C. split; [exact B|congruence].
Qed.

(* No successful call can mint credits or move time backwards. *)
Definition later (s t : state) :=
  now s <= now t /\ dominates (budget s) (budget t).
Lemma later_refl s : later s s.
Proof. split; [lia|intro; lia]. Qed.
Lemma later_chain s t u : later s t -> later t u -> later s u.
Proof.
  intros [A B] [C D]. split; [lia|]. intro i.
  specialize (B i). specialize (D i). lia.
Qed.
Definition advances s (r : output) :=
  forall p t, r = Some (ok (p,t)) -> later s t.
Lemma step_chain s (r : output) (f : packet * state -> output) :
  advances s r -> (forall p t, advances t (f (p,t))) ->
  advances s (nextR r f).
Proof.
  intros A B. destruct r as [[[p t]| |]|]; intros v u E; try discriminate.
  eapply later_chain; [eapply A; reflexivity|eapply B; exact E].
Qed.
Lemma emit_later s a r : advances s r -> advances s (emit a r).
Proof.
  unfold emit. intro A. apply step_chain; auto.
  intros p t v u. cbn. unfold deliver. destruct (before _ _); try discriminate.
  destruct a.
  - destruct (charge _ _) eqn:C; try discriminate. intro E. inversion E; subst.
    split; [apply Nat.le_refl|eapply charge_le; exact C].
  - intro E. inversion E; subst. apply later_refl.
Qed.


Ltac steps :=
  repeat match goal with
  | |- context [match charge ?xs ?bank with _ => _ end] =>
    let E := fresh "Debit" in destruct (charge xs bank) eqn:E
  | |- context [match ?x with _ => _ end] => destruct x
  end; try discriminate;
  intro DoneStep; inversion DoneStep; subst;
  split; first [cbn; lia|intro; cbn; lia|eapply charge_le; eassumption].
Lemma atom_later s a x : advances s (Some (atomic s a x)).
Proof.
  intros p t. destruct x; unfold atomic, load, observing, invalidate, sample,
    exactChance, ret; try solve [steps].
  unfold inspect, bind, observePath, deliver, ret. steps.
Qed.
Definition advancing (F : functions) := forall f p s, advances s (F f p s).
Lemma operation_later F s op p : advancing F -> advances s (perform F op p s).
Proof.
  intro H. destruct op.
  - intros v t. unfold perform, apply1, bind, ret. steps.
  - intros v t. unfold perform, fresh, ret. steps.
  - intros v t. unfold perform, replace, fresh, ret. steps.
  - unfold perform, call. destruct (before _ _); [apply H|intros ? ? E; discriminate].
  - intros v t. unfold perform, evolve, bind, ret. steps.
Qed.
Lemma term_later F e : advancing F -> forall s mode, advances s (evalTerm F mode e s).
Proof.
  intro A. induction e; intros s m; cbn [evalTerm].
  - apply emit_later, atom_later.
  - apply step_chain; [auto|]. intros p t. apply emit_later, operation_later. auto.
  - apply step_chain; [auto|]. intros p t. apply step_chain; [auto|].
    intros q u. apply emit_later. intros v w. cbn [fst snd]. unfold apply2, bind, ret. steps.
  - apply step_chain; [auto|]. auto.
  - apply step_chain; [auto|]. intros p t. unfold decide.
    destruct (before _ _); [destruct (raw (fst (p,t)))|];
      try (intros ? ? E; discriminate). destruct b; auto.
Qed.
Theorem calls_later P d : advancing (sourceCalls P d).
Proof.
  induction d; intros f v s; [intros ? ? E; discriminate|].
  cbn [sourceCalls]. unfold restore.
  apply step_chain.
  - intros p t E. exact (term_later (P f) IHd (frame s v) Transfer E).
  - intros p t q u. cbn. destruct (before _ _); try discriminate.
    intro E. inversion E; subst. split; [apply Nat.le_refl|intro; apply Nat.le_refl].
Qed.
Corollary compiled_effects P e s p t :
  evaluates P e s (ok (p,t)) -> later s t.
Proof.
  intros [d E]. rewrite compiler_correct in E.
  exact (term_later e (calls_later P d) s Transfer E).
Qed.

