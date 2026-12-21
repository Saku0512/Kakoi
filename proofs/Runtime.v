(* A single run-time representation for locals, operand temporaries and
   suspended calls. All frames share one clock, identity supply and bank. *)
From Coq Require Import List Bool Arith Lia ZArith.
Require Import Kakoi Domains Effects Paths.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Record world := Snapshot {
  balances : bank ; frontier : nat ; instant : nat ;
  entropy : nat -> nat ; transcript : list (list datum) ; bytesOut : list nat
}.
Definition World b f t g lines := Snapshot b f t g lines [].
Definition formatter := list datum -> list nat.
Definition unformatted : formatter := fun _ => [].
Definition pay w b := Snapshot b (frontier w) (instant w) (entropy w) (transcript w) (bytesOut w).
Definition elapse w n := Snapshot (balances w) (frontier w) (instant w+n)
                               (entropy w) (transcript w) (bytesOut w).
Definition consume w := Snapshot (balances w) (frontier w) (instant w)
                            (fun n => entropy w (S n)) (transcript w) (bytesOut w).
Definition outputLine w line (render:formatter) := Snapshot (balances w) (frontier w) (instant w)
                                      (entropy w) (transcript w ++ [line]) (bytesOut w ++ render line).
Definition extends w t :=
  frontier w <= frontier t /\ instant w <= instant t /\
  (forall i, i < frontier w -> balances t i <= balances w i) /\
  exists lines, transcript t = transcript w ++ lines.
Lemma extends_refl w : extends w w.
Proof. repeat split; auto. exists []. now rewrite app_nil_r. Qed.
Lemma extends_trans a b c : extends a b -> extends b c -> extends a c.
Proof.
  intros [F [T [P [u U]]]] [G [S [Q [v V]]]].
  split; [lia|]. split; [lia|]. split.
  - intros i H. specialize (P i H). specialize (Q i ltac:(lia)). lia.
  - exists (u++v). rewrite V,U,app_assoc. reflexivity.
Qed.
Lemma debit_extends w ids c :
  charge ids (balances w) = Some c -> extends w (pay w c).
Proof.
  intro H. unfold extends, pay. cbn. repeat split; auto.
  - intros i _. apply (charge_le _ _ H).
  - exists []. now rewrite app_nil_r.
Qed.

(* Coordinates within an aggregate use field IDs or array positions.
   Each restriction records the declaration that introduced it. *)
Inductive limitKind := ReadLimit | WriteLimit | Duration.
Record request := Req { location : path ; origin : nat ; kind : limitKind ; amount : nat }.
Definition kindDec (a b : limitKind) : {a=b}+{a<>b}. decide equality. Defined.
Definition sameRequest a b :=
  if list_eq_dec Nat.eq_dec (location a) (location b) then
    if kindDec (kind a) (kind b) then Nat.eqb (origin a) (origin b) else false
  else false.
Record item := Item { content : datum ; rows : layout ; history : list request }.
Definition plain v := Item v [Entry [] free []] [].
Definition fits (T : sort) p := T (content p).
Definition alive w p := before (instant w) (deadline (rows p)).
Definition installed p := Item (content p) (map resetReceipt (rows p)) (history p).
Definition paidRow e := Entry (atPath e) (own e) [].
Definition received p := Item (content p) (map paidRow (rows p)) (history p).
Definition restrictedItem p := existsb (fun e => restricted (own e)) (rows p).
Definition freshBank w n :=
  Snapshot (update (balances w) (frontier w) n) (S (frontier w))
        (instant w) (entropy w) (transcript w) (bytesOut w).
Definition extendAt p r l := Item (content p)
  (Entry (location r) l (reads l) :: rows p) (r::history p).
Definition activateOne w p r :=
  if existsb (sameRequest r) (history p) then (p,w) else
  match kind r with
  | ReadLimit => (extendAt p r (Limits [frontier w] [] None),freshBank w (amount r))
  | WriteLimit => (extendAt p r (Limits [] [frontier w] None),freshBank w (amount r))
  | Duration => (extendAt p r (Limits [] [] (Some (instant w + amount r))),w)
  end.
Fixpoint activateAll w p rs :=
  match rs with
  | [] => (p,w)
  | r::rest => let '(q,t) := activateOne w p r in activateAll t q rest end.

Lemma fresh_counter w n :
  balances (freshBank w n) (frontier w) = n /\
  forall i, i < frontier w -> balances (freshBank w n) i = balances w i.
Proof.
  unfold freshBank. cbn. unfold update. split.
  - destruct Nat.eq_dec; congruence.
  - intros. destruct Nat.eq_dec; [lia|reflexivity].
Qed.
Lemma fresh_extends w n : extends w (freshBank w n).
Proof.
  unfold extends. split; [cbn; lia|]. split; [cbn; lia|]. split.
  - intros i H. rewrite (proj2 (fresh_counter w n) i H). lia.
  - exists []. cbn. now rewrite app_nil_r.
Qed.
Theorem no_reactivation w p r :
  existsb (sameRequest r) (history p) = true -> activateOne w p r = (p,w).
Proof. unfold activateOne. now intros ->. Qed.
Lemma activate_once w p r q t : activateOne w p r = (q,t) ->
  content q = content p /\ extends w t /\ incl (history p) (history q) /\
  forall i, i < frontier w -> balances t i = balances w i.
Proof.
  unfold activateOne. destruct (existsb _ _); [|destruct (kind r)]; inversion 1; subst;
    split; try reflexivity.
  all: split; try apply extends_refl; try apply fresh_extends.
  all: split; [intros x X; cbn; auto|intros i L; try reflexivity; now apply (proj2 (fresh_counter _ _))].
Qed.
Theorem activation_preserves w p rs q t : activateAll w p rs = (q,t) ->
  content q = content p /\ extends w t /\ incl (history p) (history q) /\
  forall i, i < frontier w -> balances t i = balances w i.
Proof.
  revert w p. induction rs as [|r rs IH]; intros w p; cbn.
  - inversion 1; subst. auto using extends_refl, incl_refl.
  - destruct (activateOne w p r) as [v u] eqn:A. intro H.
    destruct (activate_once w p r A) as [E [X [I B]]].
    destruct (IH u v H) as [F [Y [J C]]].
    split; [congruence|]. split; [eapply extends_trans; eauto|].
    split; [eapply incl_tran; eauto|].
    intros i L. rewrite C, B; auto. destruct X as [D _]. lia.
Qed.

Definition observe w p :=
  if alive w p then
    match charge (gather due [] (rows p)) (balances w) with
    | Some c => ok (received p,pay w c)
    | None => fail PermissionDenied end
  else fail DeadlineReached.
Theorem observation_spends w p q t : observe w p = ok (q,t) ->
  content q = content p /\ extends w t /\
  forall i, (In i (gather due [] (rows p)) -> balances w i = S (balances t i)) /\
            (~In i (gather due [] (rows p)) -> balances w i = balances t i).
Proof.
  unfold observe. destruct (alive w p); [|discriminate].
  destruct (charge _ _) eqn:C; inversion 1; subst.
  split; [reflexivity|]. split; [eapply debit_extends; eauto|].
  exact (charge_exact _ _ C).
Qed.
Lemma observed_safe w p A : fits A p ->
  safe (fun z => fits A (fst z) /\ extends w (snd z)) (observe w p).
Proof.
  intro H. destruct (observe w p) as [[q t]| |] eqn:E.
  - destruct (observation_spends w p E) as [C [X _]].
    split; [unfold fits; cbn; now rewrite C|exact X].
  - exact Logic.I.
  - unfold observe in E. destruct (alive _ _); try discriminate.
    destruct (charge _ _); discriminate.
Qed.

Inductive cellState := Vacant | Transferred | Invalidated | Occupied (p : item).
Inductive phase := Unbound | MovedOut | Inaccessible | Usable | TimedOut.
Definition phaseOf w c := match c with
  | Vacant => Unbound | Transferred => MovedOut | Invalidated => Inaccessible
  | Occupied p => if alive w p then Usable else TimedOut end.
Definition locals := nat -> cellState.
Definition unavailable : locals := fun _ => Vacant.
Definition vacate p := if restrictedItem p then Transferred else Occupied p.
Definition retain old p := Item (content p) (replacement (rows old) (rows p))
  (filter (fun r => existsb (fun e => if list_eq_dec Nat.eq_dec (location r) (atPath e)
                                      then true else false) (rows p)) (history old)
   ++ history p).

Definition writeCell w old p :=
  if alive w p then
    match old with
    | Invalidated => stuck
    | Vacant | Transferred => ok (installed p,w)
    | Occupied v =>
      if alive w v then
        match charge (allWrites (rows v)) (balances w) with
        | Some b => ok (retain v p,pay w b)
        | None => fail PermissionDenied end
      else fail DeadlineReached end
  else fail DeadlineReached.
Theorem write_safe w old p A :
  old <> Invalidated -> fits A p ->
  safe (fun z => fits A (fst z) /\ extends w (snd z)) (writeCell w old p).
Proof.
  intros N V. unfold writeCell. destruct (alive w p); [|exact Logic.I].
  destruct old as [| | |v]; try (split; [exact V|apply extends_refl]); [contradiction|].
  destruct (alive w v); [|exact Logic.I]. destruct (charge _ _) eqn:C; [|exact Logic.I].
  split; [exact V|eapply debit_extends; eauto].
Qed.
Theorem write_agreement w old p q t : writeCell w (Occupied old) p = ok (q,t) ->
  Paths.commit (instant w) (balances w) (rows old) (rows p) =
    (true,balances t,rows q) /\ incl (history p) (history q).
Proof.
  unfold writeCell, alive, Paths.commit.
  destruct (before (instant w) (deadline (rows p))) eqn:P; [|discriminate].
  destruct (before (instant w) (deadline (rows old))) eqn:O; [|discriminate].
  destruct (charge _ _) eqn:C; inversion 1; subst.
  split; [|intros i I; cbn; apply in_or_app; auto].
  assert (B : before (instant w) (earliest (deadline (rows old)) (deadline (rows p))) = true)
    by (apply before_earliest; auto).
  now rewrite B.
Qed.

(* Declaration restrictions are staged with the write. A failed check
   yields no successor ledger and the instruction keeps the input world. *)
Definition commitWith w old p rs :=
  bind (writeCell w old p) (fun z =>
    let '(v,t) := activateAll (snd z) (fst z) rs in
    if alive t v then ok (v,t) else fail DeadlineReached).
Theorem commit_safe w old p rs A :
  old <> Invalidated -> fits A p ->
  safe (fun z => fits A (fst z) /\ extends w (snd z)) (commitWith w old p rs).
Proof.
  intros N V. unfold commitWith. eapply bind_safe; [apply write_safe; eauto|].
  intros [q t] [Q X]. cbn [fst snd] in *.
  destruct (activateAll t q rs) as [v u] eqn:E.
  destruct (activation_preserves _ _ _ E) as [C [Y _]].
  destruct (alive u v); [|exact Logic.I].
  split; [unfold fits; cbn; now rewrite C|eapply extends_trans; eauto].
Qed.
Theorem atomic_declaration_write w old p rs v u :
  commitWith w (Occupied old) p rs = ok (v,u) ->
  alive u v = true /\ content v = content p /\
  forall i, i < frontier w ->
    (In i (allWrites (rows old)) -> balances w i = S (balances u i)) /\
    (~In i (allWrites (rows old)) -> balances w i = balances u i).
Proof.
  unfold commitWith. destruct (writeCell _ _ _) as [[q t]| |] eqn:W; try discriminate.
  cbn [bind fst snd]. destruct (activateAll _ _ _) as [a b] eqn:E.
  destruct (alive _ _) eqn:A; inversion 1; subst.
  destruct (activation_preserves _ _ _ E) as [C [_ [_ F]]].
  unfold writeCell in W. destruct (alive w p), (alive w old); try discriminate.
  destruct (charge _ _) eqn:Charged; inversion W; subst.
  split; [exact A|]. split; [exact C|]. intros i I.
  rewrite (F i I). exact (charge_exact _ _ Charged i).
Qed.

Lemma deadline_stays_expired w t p :
  extends w t -> alive w p = false -> alive t p = false.
Proof.
  intros [_ [T _]]. unfold alive,before.
  destruct (deadline (rows p)); [rewrite !Nat.ltb_ge; lia|discriminate].
Qed.
Theorem expired_cannot_be_replaced w t old p rs :
  extends w t -> phaseOf w (Occupied old) = TimedOut ->
  commitWith t (Occupied old) p rs = fail DeadlineReached.
Proof.
  intros X. cbn [phaseOf]. destruct (alive w old) eqn:F; [discriminate|].
  intros _. unfold commitWith,writeCell. rewrite (@deadline_stays_expired w t old X F).
  destruct (alive t p); reflexivity.
Qed.
