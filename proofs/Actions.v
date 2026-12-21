(* Erased instructions and extrinsic stack effects. Neither the
   interpreter nor its operand stack contains a typing derivation. *)
From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime FamilyCheck.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Definition context := Runtime.locals -> Prop.
Definition stack := list item.
Record frame := Frame { regs : Runtime.locals ; args : stack ; global : world }.
Definition well (K : context) ts f := K (regs f) /\ Forall2 fits ts (args f).
Definition resultOK w K ts f := well K ts f /\ extends w (global f).
Definition holdsAt (K : context) x (A : sort) :=
  forall m, K m -> exists p, m x = Occupied p /\ fits A p.
Definition put (K : context) x A : context := fun m =>
  exists old v, K old /\ fits A v /\ m = update old x (Occupied v).
Definition taken (K : context) x : context := fun m =>
  exists old v, K old /\ old x = Occupied v /\ m = update old x (vacate v).
Definition killed (K : context) x : context := fun m =>
  exists old, K old /\ m = update old x Invalidated.
Lemma just_bound K x A : holdsAt (put K x A) x A.
Proof.
  intros m [old [v [H [V ->]]]]. exists v. split; auto.
  unfold update. destruct Nat.eq_dec; congruence.
Qed.
Lemma retained_binding K x y A B :
  x <> y -> holdsAt K x A -> holdsAt (put K y B) x A.
Proof.
  intros N H m [old [v [W [_ ->]]]]. unfold update.
  destruct Nat.eq_dec; [congruence|auto].
Qed.
Lemma never_killed_by_move K x : forall m, taken K x m -> m x <> Invalidated.
Proof.
  intros m [old [v [_ [_ ->]]]]. unfold update, vacate.
  destruct Nat.eq_dec; [destruct (restrictedItem v); discriminate|congruence].
Qed.

(* Relative paths survive aggregate construction and projection. An
   ancestor becomes a root restriction, a sibling is not retained. *)
Definition relocate (f : path -> path) e := Entry (f (atPath e)) (own e) (due e).
Definition relocateReq (f : path -> path) r := Req (f (location r)) (origin r) (kind r) (amount r).
Definition mapPaths f p := Item (content p) (map (relocate f) (rows p))
                                       (map (relocateReq f) (history p)).
Definition shift p := match p with [] => [] | i::rest => S i::rest end.
Definition joinItems v p q := Item v (rows p ++ rows q) (history p ++ history q).
Definition inside i p :=
  match p with [] => true | j::_ => Nat.eqb i j end.
Definition selectItem (i : nat) p v :=
  Item v (timer (rows p) ::
    map (relocate (@tl nat)) (filter (fun e => inside i (atPath e)) (rows p)))
    (map (relocateReq (@tl nat)) (filter (fun r => inside i (location r)) (history p))).
Lemma selected_path i p e :
  In e (rows p) -> (inside i (atPath e) = true <-> affected [i] e).
Proof.
  intros _. unfold affected. rewrite <- !prefix_exact. unfold inside. destruct (atPath e) as [|j more].
  - cbn; tauto.
  - cbn. destruct more; cbn; rewrite ?andb_true_r,?andb_false_r; rewrite ?(Nat.eqb_sym j i); destruct (Nat.eqb i j); cbn; intuition discriminate.
Qed.

Definition unaryItem u p v :=
  match u with
  | Field i => selectItem i p v
  | Matches _ | Member _ => Item v [timer (rows p)] []
  | _ => Item v (rows p) (history p) end.
Definition pairItem op p q v :=
  match op with
  | Compare _ | CompareBy _ _ => Item v [timer (rows p);timer (rows q)] []
  | PrependField i => joinItems v (mapPaths (cons i) p) q
  | Cons => joinItems v (mapPaths (cons 0) p) (mapPaths shift q)
  | Index =>
    let i := match content q with Int z => Z.to_nat z | _ => 0 end in
    let r := selectItem i p v in Item v (timer (rows q)::rows r) (history r)
  | ComputeBy _ | NumOp _ => joinItems v p q end.
Lemma unary_content u p v : content (unaryItem u p v) = v.
Proof. destruct u; reflexivity. Qed.
Lemma binary_content op p q v : content (pairItem op p q v) = v.
Proof. destruct op; reflexivity. Qed.

(* Above a call, the temporary stack holds the last argument first. *)
Definition releaseFrom n (m:Runtime.locals) : Runtime.locals :=
  fun i => if Nat.ltb i n then m i else Vacant.
Definition released n (K:context) : context :=
  fun m => exists old, K old /\ m = releaseFrom n old.
Inductive instruction :=
| CheckDeath (p : Sets.pred datum)
| ReleaseFrom (n:nat)
| Push (v : datum) | Drop | Peek (x : nat) | Borrow (x:nat) | IndexAt (x : nat) | Take (x : nat)
| WriteTo (x : nat) (limits : list request) | Invalidate (x : nat) | ObserveTop
| Decorate (rs : list request) | Unary (u : unary) | Binary (op : pairOp)
| RandomFix (test:Sets.pred datum) (pick:nat -> datum)
| Generate (pick : nat -> datum)
| Sample (xs : list datum) | Probability (tree : Chance.tree)
| Tick (delta : nat) | Line (render:formatter) (arity : nat)
| FirstTag (rs : list row) (check : Z -> bool) (rules : nat -> list request)
| OffsetTag (subtract : bool)
| CheckReceiver (x : nat)
| ChangeTag (rs : list row) (check : Z -> bool) (rules : nat -> list request).

Definition taggedItem (w : world) (p : item) (rules : nat -> list request)
    (r : result value) : result (item * world) :=
  bind r (fun v => match v with
  | Tagged j z => ok (activateAll w (Item (FamilyData j z) (rows p) (history p)) (rules j))
  | _ => stuck end).
Definition tagAction w p rs test rules initial :=
  match initial,content p with
  | true,Int z => taggedItem w p rules (activate rs test z)
  | false,FamilyData i z => taggedItem w p rules (advance rs test i z)
  | _,_ => stuck end.
Definition pending : sort := fun v => exists i z, v = FamilyData i z.
Definition tagInput (initial : bool) := if initial then ints else pending.
Lemma tag_safe w p rs test rules initial :
  fits (tagInput initial) p ->
  safe (fun z => fits (tagged (router rs test)) (fst z) /\ extends w (snd z))
       (tagAction w p rs test rules initial).
Proof.
  intro H.
  assert (S : forall r, safe (Families.belongs (router rs test)) r ->
    safe (fun z => fits (tagged (router rs test)) (fst z) /\ extends w (snd z))
         (taggedItem w p rules r)).
  { intros r R. unfold taggedItem. eapply bind_safe; [exact R|].
    intros v [i [z [-> [M F]]]]. cbn [safe].
    destruct (activateAll _ _ _) as [q t] eqn:A.
    destruct (activation_preserves _ _ _ A) as [C [X _]].
    split; [exists i,z; auto|exact X]. }
  destruct initial.
  - destruct H as [z E]. unfold tagAction. rewrite E. apply S.
    unfold activate. destruct (find _ _); [apply Families.commit_safe|exact Logic.I].
  - destruct H as [i [z E]]. unfold tagAction. rewrite E. apply S.
    unfold advance. destruct (present _ _); [apply Families.route_safe|exact Logic.I].
Qed.

Definition liftItem m vs r :=
  bind r (fun z => ok (Frame m (fst z::vs) (snd z))).
(* Counter charging depends on membership, not multiplicity. A loop such as
   n += i must not double its inherited receipts on every replacement. *)
Definition rowDec (a b : entry) : {a=b}+{a<>b}.
Proof.
  decide equality; try apply list_eq_dec,Nat.eq_dec.
  decide equality; try apply list_eq_dec,Nat.eq_dec. decide equality;apply Nat.eq_dec.
Defined.
Definition requestDec (a b : request) : {a=b}+{a<>b}.
Proof. decide equality;auto using Nat.eq_dec,kindDec. apply list_eq_dec,Nat.eq_dec. Defined.
Definition compact p := Item (content p) (nodup rowDec (rows p)) (nodup requestDec (history p)).
Lemma compact_rows p e : In e (rows (compact p)) <-> In e (rows p).
Proof. apply nodup_In. Qed.
Lemma compact_requests p e : In e (history (compact p)) <-> In e (history p).
Proof. apply nodup_In. Qed.
Lemma compact_deadlines p n : before n (deadline (rows (compact p))) = true <->
                               before n (deadline (rows p)) = true.
Proof. rewrite !deadline_exact. setoid_rewrite compact_rows. reflexivity. Qed.
Lemma compact_gather p f path i :
  In i (gather f path (rows (compact p))) <-> In i (gather f path (rows p)).
Proof. rewrite !gather_exact. setoid_rewrite compact_rows. reflexivity. Qed.
Definition stepOp (ins : instruction) f : result frame :=
  let '(Frame m vs w) := f in
  match ins, vs with
  | CheckDeath test,p::rest =>
    if alive w p then match test (content p) with
    | Some b => ok (Frame m (plain (Truth b)::p::rest) w)
    | None => fail PredicateFailed end else fail DeadlineReached
  | ReleaseFrom n,_ => ok (Frame (releaseFrom n m) vs w)
  | Push v,_ => ok (Frame m (plain v::vs) w)
  | Drop,_::rest => ok (Frame m rest w)
  | Peek x,_ =>
    match m x with
    | Occupied p => liftItem m vs (observe w p)
    | _ => stuck end
  | Borrow x,_ =>
    match m x with
    | Occupied p => if alive w p then ok (Frame m (p::vs) w) else fail DeadlineReached
    | _ => stuck end
  | CheckReceiver x,_ =>
    match m x with
    | Occupied p => if alive w p then ok (Frame m vs w) else fail DeadlineReached
    | _ => stuck end
  | IndexAt x,q::rest =>
    match m x with
    | Occupied p =>
      if alive w p && alive w q then
        bind (pairEval Index (content p) (content q))
          (fun v => liftItem m rest (observe w (pairItem Index p q v)))
      else fail DeadlineReached
    | _ => stuck end
  | Take x,_ =>
    match m x with
    | Occupied p =>
      if alive w p then ok (Frame (update m x (vacate p)) (p::vs) w)
      else fail DeadlineReached
    | _ => stuck end
  | WriteTo x rs,p::rest =>
    bind (commitWith w (m x) p rs) (fun z =>
      ok (Frame (update m x (Occupied (compact (fst z)))) rest (snd z)))
  | Invalidate x,_ =>
    match m x with
    | Occupied p =>
      if alive w p then
        match charge (allWrites (rows p)) (balances w) with
        | Some c => ok (Frame (update m x Invalidated) vs (pay w c))
        | None => fail PermissionDenied end
      else fail DeadlineReached
    | _ => stuck end
  | ObserveTop,p::rest => liftItem m rest (observe w p)
  | Decorate rs,p::rest =>
    let '(q,t) := activateAll w p rs in
    if alive t q then ok (Frame m (q::rest) t) else fail DeadlineReached
  | Unary u,p::rest =>
    if alive w p then bind (unaryEval u (content p))
      (fun v => ok (Frame m (unaryItem u p v::rest) w))
    else fail DeadlineReached
  | Binary o,q::p::rest =>
    if alive w p && alive w q then bind (pairEval o (content p) (content q))
      (fun v => ok (Frame m (pairItem o p q v::rest) w))
    else fail DeadlineReached
  | RandomFix test g,p::rest =>
    if alive w p then
      match test (content p) with
      | Some true => ok (Frame m (p::rest) w)
      | Some false => ok (Frame m (Item (g (entropy w 0)) (rows p) (history p)::rest) (consume w))
      | None => fail PredicateFailed end
    else fail DeadlineReached
  | Generate g,_ => ok (Frame m (plain (g (entropy w 0))::vs) (consume w))
  | Sample xs,_ =>
    match choose xs (entropy w 0) with
    | Some v => ok (Frame m (plain v::vs) (consume w))
    | None => stuck end
  | Probability t,_ =>
    match Chance.odds t with
    | Some q => ok (Frame m (plain (Ratio q)::vs) w) | None => stuck end
  | Tick n,_ => ok (Frame m vs (elapse w n))
  | Line render n,_ =>
    if n <=? length vs then
      if forallb (alive w) (firstn n vs) then
        ok (Frame m (skipn n vs) (outputLine w (rev (map content (firstn n vs))) render))
      else fail DeadlineReached
    else stuck
  | FirstTag rs test rules,p::rest =>
    if alive w p then liftItem m rest (tagAction w p rs test rules true)
    else fail DeadlineReached
  | OffsetTag sub,q::p::rest =>
    if alive w p && alive w q then
      match content p,content q with
      | FamilyData i z, Int n =>
        ok (Frame m (joinItems (FamilyData i (if sub then z-n else z+n)%Z) p q::rest) w)
      | _,_ => stuck end
    else fail DeadlineReached
  | ChangeTag rs test rules,p::rest =>
    if alive w p then liftItem m rest (tagAction w p rs test rules false)
    else fail DeadlineReached
  | _,_ => stuck end.

Record declarations := Decls { declared : nat -> sort ; mutableAt : nat -> bool }.
Definition canPut D x (K : context) := forall m, K m ->
  m x <> Invalidated /\ (m x = Vacant \/ mutableAt D x = true).
Inductive effect (D : declarations) :
    context -> list sort -> instruction -> context -> list sort -> Prop :=
| DeathTest K s A test : effect D K (A::s) (CheckDeath test) K (bools::A::s)
| Release K s n : effect D K s (ReleaseFrom n) (released n K) s
| Const K s v (A : sort) : A v -> effect D K s (Push v) K (A::s)
| Discard K s A : effect D K (A::s) Drop K s
| Read K s x A : holdsAt K x A -> effect D K s (Peek x) K (A::s)
| BorrowLive K s x A : holdsAt K x A -> effect D K s (Borrow x) K (A::s)
| Receiver K s x A : holdsAt K x A -> effect D K s (CheckReceiver x) K s
| ReadIndex K s x A B : holdsAt K x A -> signature2 Index A ints B ->
    effect D K (ints::s) (IndexAt x) K (B::s)
| Transfer K s x A : holdsAt K x A -> effect D K s (Take x) (taken K x) (A::s)
| Store K s x rs : canPut D x K ->
    effect D K (declared D x::s) (WriteTo x rs) (put K x (declared D x)) s
| Die K s x A : holdsAt K x A -> mutableAt D x = true ->
    effect D K s (Invalidate x) (killed K x) s
| See K s A : effect D K (A::s) ObserveTop K (A::s)
| LimitsOf K s A rs : effect D K (A::s) (Decorate rs) K (A::s)
| One K s A B u : signature1 u A B -> effect D K (A::s) (Unary u) K (B::s)
| Two K s A B C o : signature2 o A B C ->
    effect D K (B::A::s) (Binary o) K (C::s)
| ReplaceRandom K s test g (A B:sort) :
    (forall v, A v -> test v = Some true -> B v) -> (forall n, B (g n)) ->
    effect D K (A::s) (RandomFix test g) K (B::s)
| Generated K s g (A : sort) : (forall n, A (g n)) -> effect D K s (Generate g) K (A::s)
| Random K s xs A : xs <> [] -> Forall A xs ->
    effect D K s (Sample xs) K (A::s)
| Exact K s t : Chance.total t -> effect D K s (Probability t) K (ratios::s)
| Wait K s n : effect D K s (Tick n) K s
| Print K s ts render : effect D K (ts++s) (Line render (length ts)) K s
| Tag K s rs test rules : familyOK rs = true ->
    effect D K (ints::s) (FirstTag rs test rules) K (tagged (router rs test)::s)
| ArithmeticTag K s rs test sub :
    effect D K (ints::tagged (router rs test)::s) (OffsetTag sub) K (pending::s)
| Route K s rs test rules : familyOK rs = true ->
    effect D K (pending::s) (ChangeTag rs test rules) K (tagged (router rs test)::s).

Lemma split_stack ts s vs : Forall2 fits (ts++s) vs ->
  length ts <= length vs /\ Forall2 fits ts (firstn (length ts) vs) /\
  Forall2 fits s (skipn (length ts) vs).
Proof.
  revert vs. induction ts as [|t ts IH]; intros vs H; cbn; auto.
  - split; [lia|]. split; auto.
  - inversion H as [|? v ? rest Head Tail]; subst. cbn. destruct (IH _ Tail) as [N [P Q]]. split; [lia|]. split; auto.
Qed.
Lemma lift_safe (K : context) m vs w A s r :
  K m -> Forall2 fits s vs ->
  safe (fun z => fits A (fst z) /\ extends w (snd z)) r ->
  safe (resultOK w K (A::s)) (liftItem m vs r).
Proof.
  intros H F R. unfold liftItem. eapply bind_safe; [exact R|].
  intros [p u] [P U]. split; [split; [exact H|constructor; assumption]|exact U].
Qed.
Lemma output_extends w xs render : extends w (outputLine w xs render).
Proof. unfold extends, outputLine. cbn; repeat split; eauto. Qed.
Lemma time_extends w n : extends w (elapse w n).
Proof.
  unfold extends, elapse. cbn. repeat split; try lia. exists []. now rewrite app_nil_r.
Qed.
Lemma draw_extends w : extends w (consume w).
Proof.
  unfold extends, consume. cbn. repeat split; try lia. exists []. now rewrite app_nil_r.
Qed.

Ltac unstack :=
  match goal with H : Forall2 fits (_::_) _ |- _ =>
    let head := fresh "head" in let tail := fresh "tail" in
    let p := fresh "p" in let vs := fresh "vs" in
    inversion H as [|? p ? vs head tail]; subst; clear H
  end.
Ltac finish_stack :=
  split; [split; [assumption|constructor; [assumption|assumption]]|apply extends_refl].
Theorem instruction_preservation D K s op J us :
  effect D K s op J us -> forall f, well K s f ->
  safe (resultOK (global f) J us) (stepOp op f).
Proof.
  induction 1; intros [m vs w] [W F]; cbn in W,F;
    repeat unstack; cbn [stepOp global].
  - destruct (alive _ _);[|exact Logic.I].
    destruct (test _) as [b|];[|exact Logic.I].
    split;[split;[exact W|constructor;[exists b;reflexivity|constructor;assumption]]|apply extends_refl].
  - split; [split;[exists m;auto|exact F]|apply extends_refl].
  - split; [split; [exact W|constructor; [exact H|exact F]]|apply extends_refl].
  - split; [split; assumption|apply extends_refl].
  - destruct (H m W) as [v [V P]]. rewrite V. eapply lift_safe; eauto using observed_safe.
  - destruct (H m W) as [v [V P]]. rewrite V. destruct (alive _ _); [|exact Logic.I].
    split; [split;[exact W|constructor;assumption]|apply extends_refl].
  - destruct (H m W) as [v [V P]]. rewrite V. destruct (alive _ _); [|exact Logic.I].
    split; [split;assumption|apply extends_refl].
  - destruct (H m W) as [v [V P]]. rewrite V.
    destruct (_ && _); [|exact Logic.I].
    eapply bind_safe; [exact (pair_safe _ _ H0 P head)|].
    intro a. intros T. eapply lift_safe; [exact W|exact tail|].
    apply observed_safe. unfold fits. rewrite binary_content. exact T.
  - destruct (H m W) as [v [V P]]. rewrite V. destruct (alive _ _); [|exact Logic.I].
    split; [split; [exists m,v; auto|constructor; assumption]|apply extends_refl].
  - eapply bind_safe; [apply Runtime.commit_safe; [apply (proj1 (H m W))|exact head]|].
    intros [v t] [V X]. split; [split; [exists m,(compact v);split;[exact W|split;[exact V|reflexivity]]|exact tail]|exact X].
  - destruct (H m W) as [v [V P]]. rewrite V. destruct (alive _ _); [|exact Logic.I].
    destruct (charge _ _) eqn:C; [|exact Logic.I].
    split; [split; [exists m; auto|exact F]|eapply debit_extends; eauto].
  - eapply lift_safe; eauto using observed_safe.
  - destruct (activateAll _ _ _) as [q t] eqn:E.
    destruct (activation_preserves _ _ _ E) as [V [X _]].
    destruct (alive _ _); [|exact Logic.I]. split; [|exact X].
    split; [exact W|constructor; [unfold fits; rewrite V; exact head|exact tail]].
  - destruct (alive _ _); [|exact Logic.I].
    eapply bind_safe; [eapply unary_safe; [exact H|exact head]|].
    intros v V. split; [|apply extends_refl]. split; [exact W|].
    constructor; [unfold fits; rewrite unary_content; exact V|assumption].
  - destruct (_ && _); [|exact Logic.I].
    eapply bind_safe; [eapply pair_safe; [exact H|eassumption|eassumption]|].
    intros v V. split; [|apply extends_refl]. split; [exact W|].
    constructor; [unfold fits; rewrite binary_content; exact V|assumption].
  - destruct (alive _ _);[|exact Logic.I].
    destruct (test (content p)) as [[]|] eqn:E;try exact Logic.I.
    + split;[split;[exact W|constructor;[eapply H;eauto|exact tail]]|apply extends_refl].
    + split;[split;[exact W|constructor;[apply H0|exact tail]]|apply draw_extends].
  - split; [split; [exact W|constructor; [apply H|exact F]]|apply draw_extends].
  - destruct (choice_valid (entropy w 0) H H0) as [v [E V]]. rewrite E.
    split; [split; [exact W|constructor; [exact V|exact F]]|apply draw_extends].
  - apply Chance.exact_paths in H as [a C]. unfold Chance.odds. rewrite C.
    destruct a. split; [split; [exact W|constructor; [eexists; reflexivity|exact F]]|apply extends_refl].
  - split; [split; assumption|apply time_extends].
  - destruct (split_stack ts s F) as [N [P Q]]. apply Nat.leb_le in N. rewrite N.
    destruct (forallb _ _); [|exact Logic.I]. split; [split; assumption|apply output_extends].
  - destruct (alive _ _); [|exact Logic.I]. eapply lift_safe; eauto using tag_safe.
  - destruct (_ && _); [|exact Logic.I].
    match goal with U : fits (tagged _ ) _ |- _ => destruct U as [i [z [-> _]]] end.
    destruct head as [n ->]. split; [split; [exact W|constructor; [eexists _,_; reflexivity|assumption]]|apply extends_refl].
  - destruct (alive _ _); [|exact Logic.I]. eapply lift_safe; eauto using tag_safe.
Qed.

(* This property is independent of the flow context. Weakening a context
   cannot change what a register may physically contain. *)
Definition resident D (m : Runtime.locals) :=
  forall x p, m x = Occupied p -> fits (declared D x) p.
Lemma replace_resident D m x c :
  resident D m -> (forall p, c = Occupied p -> fits (declared D x) p) ->
  resident D (update m x c).
Proof.
  intros H X i v. unfold update. destruct Nat.eq_dec; [subst; auto|apply H].
Qed.
Lemma register_change op m vs w f :
  stepOp op (Frame m vs w) = ok f ->
  (exists n, regs f = releaseFrom n m) \/ regs f = m \/
  (exists x p, m x = Occupied p /\ regs f = update m x (vacate p)) \/
  (exists x, regs f = update m x Invalidated) \/
  (exists x rs, op = WriteTo x rs).
Proof.
  destruct op.
  all: intro E; try solve [right; right; right; eexists _,_; reflexivity].
  all: unfold stepOp, liftItem, bind in E;
    repeat match type of E with
    | context [match ?x with _ => _ end] => destruct x eqn:?; try discriminate
    end; inversion E; subst; cbn; eauto 8.
Qed.
Theorem registers_preserved D K s op J t m vs w f :
  effect D K s op J t -> K m -> Forall2 fits s vs -> resident D m ->
  stepOp op (Frame m vs w) = ok f -> resident D (regs f).
Proof.
  intros T H V R E. destruct (register_change op m vs w E) as
    [[n ->]|[->|[[x [p [X ->]]]|[[x ->]|[x [rs ->]]]]]]; auto.
  - intros i p C. unfold releaseFrom in C. destruct (Nat.ltb _ _) eqn:U;[exact (R i p C)|discriminate].
  - apply replace_resident; auto. unfold vacate. destruct (restrictedItem p);
      intros v Y; inversion Y; subst; eauto.
  - apply replace_resident; auto. discriminate.
  - inversion T; subst. unstack. cbn [stepOp] in E.
    match goal with C : canPut _ _ _ |- _ =>
      pose proof (@Runtime.commit_safe w (m x) _ rs _ (proj1 (C m H)) head) as S end.
    destruct (commitWith _ _ _ _) as [[q u]| |]; inversion E; subst.
    apply replace_resident; auto. intros v B. inversion B; subst. exact (proj1 S).
Qed.
