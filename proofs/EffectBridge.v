From Coq Require Import List Arith Bool Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions PathLaws DraftEffects.
Import ListNotations.
Definition limitOf e := Limit (atPath e) (reads (own e)) (writes (own e))
                                (expiry (own e)) (due e).
Definition limitsOf p := map limitOf (rows p).
Definition status {X} (r:result X) :=
  match r with
  | ok _ => Allowed | fail DeadlineReached => Expired
  | fail PermissionDenied => Exhausted | _ => Unavailable end.
Lemma clock_exact n m :
  before n (deadline m) = true <-> liveAt n (map limitOf m).
Proof.
  rewrite deadline_exact. unfold liveAt. split.
  - intros H r R d E. apply in_map_iff in R as [e [<- I]].
    specialize (H e I). cbn [limitOf expires] in E. rewrite E in H. apply Nat.ltb_lt,H.
  - intros H e I. specialize (H _ (in_map limitOf _ _ I)).
    cbn [limitOf expires] in H. destruct (expiry _) as [d|];[apply Nat.ltb_lt,H;auto|auto].
Qed.
Lemma restriction_exact p : restrictedItem p = true <-> constrained (limitsOf p).
Proof.
  unfold restrictedItem,constrained,limitsOf. rewrite existsb_exists. split.
  - intros [e [I E]]. exists (limitOf e). split;[apply in_map,I|].
    cbn [limitOf readIds writeIds expires]. unfold restricted in E.
    destruct (reads _),(writes _),(expiry _);intuition congruence.
  - intros [r [I E]]. apply in_map_iff in I as [e [<- J]].
    exists e. split;[assumption|]. cbn [limitOf readIds writeIds expires] in E.
    unfold restricted. destruct (reads _),(writes _),(expiry _);intuition congruence.
Qed.
Lemma touch_exact m path i :
  In i (gather due path m) <-> readSet (map limitOf m) path i.
Proof.
  rewrite gather_exact. unfold readSet,intersects,affected. split.
  - intros [e [I [[A|A] D]]];exists (limitOf e);split;try now apply in_map.
    all: cbn [coordinate limitOf unpaid];tauto.
  - intros [r [I [A D]]]. apply in_map_iff in I as [e [<- J]].
    exists e. cbn [coordinate limitOf unpaid] in *. tauto.
Qed.
Lemma outgoing_exact m i : In i (allWrites m) <-> writeSet (map limitOf m) i.
Proof.
  unfold allWrites,writeSet. rewrite in_flat_map. split.
  - intros [e [I E]]. exists (limitOf e). split;[apply in_map,I|exact E].
  - intros [r [I E]]. apply in_map_iff in I as [e [<- J]]. exists e;auto.
Qed.
Lemma funds ids b req :
  (forall i, In i ids <-> req i) -> (affordable ids b = true <-> canPay req b).
Proof.
  intros R. unfold affordable,canPay. rewrite forallb_forall.
  setoid_rewrite Nat.ltb_lt. setoid_rewrite R. reflexivity.
Qed.
Lemma billed ids b req c :
  (forall i, In i ids <-> req i) -> charge ids b = Some c -> spent req b c.
Proof.
  intros R H i. rewrite <- R. exact (charge_exact _ _ H i).
Qed.
Lemma selected_clock p i v n :
  before n (deadline (rows (selectItem i p v))) = true <-> before n (deadline (rows p)) = true.
Proof.
  rewrite !deadline_exact. cbn [selectItem rows]. split.
  - intro H. apply deadline_exact. apply (H (timer (rows p))). now left.
  - intros H e [<-|J].
    + apply deadline_exact,H.
    + apply in_map_iff in J as [x [<- I]]. apply filter_In in I. apply (H x), I.
Qed.
Lemma descend_clock w p path : alive w (descend path p) = alive w p.
Proof.
  revert p. induction path;intro p;[reflexivity|]. cbn [descend]. rewrite IHpath.
  unfold alive. apply Bool.eq_true_iff_eq. apply selected_clock.
Qed.
Theorem read_exact w p path d :
  status (observe w (descend path p)) = d <->
  reading (instant w) (limitsOf p) path (balances w) d.
Proof.
  assert (H:reading (instant w) (limitsOf p) path (balances w)
     (status (observe w (descend path p)))).
  { unfold reading,observe,charge,limitsOf. rewrite descend_clock,chain_gather. unfold alive.
    pose proof (clock_exact (instant w) (rows p)) as L.
    pose proof (funds _ (balances w) _ (touch_exact (rows p) path)) as C.
    destruct (before _ _), (affordable _ _);cbn [status];constructor;intuition discriminate. }
  split;[intros <-;exact H|intro D;eapply access_unique;eauto].
Qed.
Theorem read_debit w p path q t : observe w (descend path p) = ok (q,t) ->
  spent (readSet (limitsOf p) path) (balances w) (balances t).
Proof.
  unfold observe. rewrite chain_gather. destruct (alive _ _);try discriminate.
  destruct (charge _ _) eqn:C;inversion 1;subst. eapply billed;[apply touch_exact|exact C].
Qed.

Theorem write_exact w p q d :
  status (writeCell w (Occupied p) q) = d <->
  overwriting (instant w) (limitsOf p) (limitsOf q) (balances w) d.
Proof.
  assert (H:overwriting (instant w) (limitsOf p) (limitsOf q) (balances w)
     (status (writeCell w (Occupied p) q))).
  { unfold overwriting,limitsOf,writeCell,alive,charge.
    pose proof (clock_exact (instant w) (rows p)).
    pose proof (clock_exact (instant w) (rows q)).
    pose proof (funds _ (balances w) _ (outgoing_exact (rows p))).
    destruct (before _ (deadline (rows q))), (before _ (deadline (rows p))), (affordable _ _);
      cbn [status];constructor;intuition discriminate. }
  split;[intros <-;exact H|intro D;eapply access_unique;eauto].
Qed.
Theorem write_debit w p q v t : writeCell w (Occupied p) q = ok (v,t) ->
  spent (writeSet (limitsOf p)) (balances w) (balances t) /\
  (forall n, liveAt n (limitsOf v) <-> liveAt n (limitsOf p) /\ liveAt n (limitsOf q)).
Proof.
  unfold writeCell. destruct (alive w q),(alive w p);try discriminate.
  destruct (charge _ _) eqn:C;inversion 1;subst. split.
  - eapply billed;[apply outgoing_exact|exact C].
  - intro n. unfold limitsOf. rewrite <- !clock_exact. apply no_extension.
Qed.
Definition removed {A} (r:result A) p :=
  match r with ok _ => match vacate p with Transferred => true | _ => false end
    | _ => false end.
Theorem take_exact m vs w x p d lost :
  m x = Occupied p ->
  let r := stepOp (Take x) (Frame m vs w) in
  (status r = d /\ removed r p = lost <-> transferResult (instant w) (limitsOf p) d lost).
Proof.
  intro X. cbv zeta. cbn [stepOp]. rewrite X.
  assert (L:alive w p = true <-> liveAt (instant w) (limitsOf p)) by apply clock_exact.
  pose proof (restriction_exact p) as C. unfold removed,vacate.
  destruct (alive w p), (restrictedItem p);cbn [status];split;
    [intros [<- <-];constructor;intuition discriminate|inversion 1;intuition discriminate
    |intros [<- <-];constructor;intuition discriminate|inversion 1;intuition discriminate
    |intros [<- <-];constructor;intuition discriminate|inversion 1;intuition discriminate
    |intros [<- <-];constructor;intuition discriminate|inversion 1;intuition discriminate].
Qed.
Theorem loan_exact m vs w x p : m x = Occupied p ->
  (stepOp (Borrow x) (Frame m vs w) = ok (Frame m (p::vs) w) <->
   liveAt (instant w) (limitsOf p)).
Proof.
  intro X. cbn [stepOp]. rewrite X. unfold alive,limitsOf. rewrite <- clock_exact.
  destruct (before _ _);intuition congruence.
Qed.
Theorem overwrite_denial_opaque w p q u v :
  limitsOf p = limitsOf u -> limitsOf q = limitsOf v ->
  status (writeCell w (Occupied p) q) = status (writeCell w (Occupied u) v).
Proof.
  intros P Q. rewrite write_exact,P,Q,<-write_exact. reflexivity.
Qed.
Theorem selection_opaque w p q path :
  limitsOf p = limitsOf q ->
  status (observe w (descend path p)) = status (observe w (descend path q)).
Proof. intros P. rewrite read_exact,P,<-read_exact. reflexivity. Qed.

Lemma survives_read old new path i :
  In i (gather due path (replacement old new)) <->
  retainedRead (map limitOf old) (map limitOf new) path i.
Proof.
  unfold replacement,retainedRead,surviving. rewrite gather_exact. split.
  - intros [e [[<-|I] [A D]]];[contradiction|].
    apply in_map_iff in I as [x [<- R]]. exists (limitOf x).
    split.
    + apply in_app_or in R as [R|R];[right|now left;apply in_map].
      apply retained_exact in R as [K [t [T E]]]. split;[apply in_map,K|].
      exists (limitOf t). split;[apply in_map,T|symmetry;exact E].
    + unfold affected in A. unfold intersects. cbn [atPath resetReceipt coordinate limitOf] in *.
      split;[tauto|exact D].
  - intros [r [S [A D]]].
    assert (I:exists x, limitOf x = r /\ In x (retainedRows old new ++ new)).
    { destruct S as [N|[O [t [N E]]]].
      - apply in_map_iff in N as [x [X Y]]. exists x. split;[exact X|apply in_or_app;auto].
      - apply in_map_iff in O as [x [<- X]],N as [y [<- Y]].
        exists x. split;[reflexivity|]. apply in_or_app. left. apply retained_exact.
        split;[exact X|exists y;split;[exact Y|symmetry;exact E]]. }
    destruct I as [x [<- I]]. exists (resetReceipt x). split;[right;apply in_map,I|].
    split;[|exact D]. unfold affected. unfold intersects in A.
    cbn [atPath resetReceipt coordinate limitOf] in *. tauto.
Qed.
Theorem charges_after_replacement w p q v t path i :
  writeCell w (Occupied p) q = ok (v,t) ->
  (readSet (limitsOf v) path i <-> retainedRead (limitsOf p) (limitsOf q) path i).
Proof.
  unfold writeCell. destruct (alive w q),(alive w p);try discriminate.
  destruct (charge _ _);inversion 1;subst. unfold limitsOf.
  rewrite <- touch_exact. apply survives_read.
Qed.
Theorem move_source m vs w x p f : m x = Occupied p ->
  stepOp (Take x) (Frame m vs w) = ok f ->
  global f = w /\ args f = p::vs /\
  (Actions.regs f x = Transferred <-> constrained (limitsOf p)) /\
  (Actions.regs f x = Occupied p <-> ~constrained (limitsOf p)) /\
  (forall y, y <> x -> Actions.regs f y = m y).
Proof.
  intro X. cbn [stepOp]. rewrite X. destruct (alive _ _);inversion 1;subst.
  cbn [Actions.regs global args]. rewrite <- restriction_exact.
  unfold vacate,update. destruct (restrictedItem p), (Nat.eq_dec x x);
    try contradiction;repeat split;try congruence;intros;try congruence;
    destruct (Nat.eq_dec y x);congruence.
Qed.
