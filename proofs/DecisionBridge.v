From Coq Require Import List Arith ZArith Lia.
Require Import Modules Verdicts DraftDecisions.
Import ListNotations.

Lemma minimum_fold xs e : firstMinimum priority (xs++[e]) (fold_right prefer e xs).
Proof.
  induction xs as [|x xs IH].
  - exists [],[]. repeat split;constructor.
  - cbn [List.app fold_right]. apply minimum_cons. remember (fold_right prefer e xs) as v in *. unfold prefer.
    destruct (priority x <=? priority v) eqn:E.
    + left. split;auto. apply Nat.leb_le in E. apply Forall_forall.
      intros b H. exact (Nat.le_trans _ _ _ E (minimum_bound _ _ _ IH _ H)).
    + right. apply Nat.leb_gt in E;auto.
Qed.
Theorem phase_selection_exact n ds hs e a :
  primaryFailure n ds hs e = a <->
  firstMinimum priority (map (reconcile e) (candidates n ds hs) ++ [e]) a.
Proof.
  split;[intros <-;apply minimum_fold|apply minimum_unique;apply minimum_fold].
Qed.

Definition normalResult (x:diagnosed rankState) :=
  match x with Accepted s => falls (fst s) | _ => false end.
Definition transfer (run:stepRank) j (a b:diagnosed rankState) :=
  exists s, a=Accepted s /\ run j s=b.
Definition evaluateRanks run n j (x:diagnosed rankState) :=
  advance x (ranks run n j).
Lemma advance_stops x f : normalResult x = false -> advance x f = x.
Proof. destruct x;cbn [advance normalResult];auto. intros ->. reflexivity. Qed.
Lemma advance_assoc x f g :
  advance (advance x f) g = advance x (fun y => advance (f y) g).
Proof. destruct x;cbn [advance];auto. destruct (falls _) eqn:E;auto. apply advance_stops,E. Qed.
Lemma one_exact run j x y :
  advance x (run j) = y <-> visit normalResult (transfer run) 1 j x y.
Proof.
  destruct (normalResult x) eqn:N.
  - destruct x as [s|];[|discriminate]. cbn [normalResult] in N.
    cbn [advance]. rewrite N. split.
    + intros <-. econstructor 3;[exact N|exists s;split;reflexivity|constructor].
    + inversion 1;subst;try congruence.
      * cbn [normalResult] in H1; congruence.
      *
      match goal with V:visit _ _ 0 _ _ _, T:transfer _ _ _ _ |- _ =>
        inversion V;subst;destruct T as [u [E R]];inversion E;subst;auto end.
  - rewrite advance_stops by exact N. rewrite stopped by exact N. intuition congruence.
Qed.
Theorem rank_order_exact run n j x y :
  evaluateRanks run n j x = y <->
  visit normalResult (transfer run) (Pos.to_nat n) j x y.
Proof.
  revert x y j. induction n as [m IH|m IH|];intros x y j.
  - replace (Pos.to_nat (xI m)) with (Pos.to_nat m + (Pos.to_nat m + 1)) by lia.
    rewrite visit_split. setoid_rewrite visit_split.
    rewrite positive_nat_Z. replace (j+Z.pos m+Z.pos m)%Z with (j+2*Z.pos m)%Z by lia.
    setoid_rewrite <- IH. setoid_rewrite <- one_exact.
    unfold evaluateRanks. cbn [ranks]. rewrite <- advance_assoc, <- advance_assoc.
    split;[intros <-;eauto|intros [? [<- [? [<- <-]]]];reflexivity].
  - replace (Pos.to_nat (xO m)) with (Pos.to_nat m + Pos.to_nat m) by lia.
    rewrite visit_split,positive_nat_Z. setoid_rewrite <- IH.
    unfold evaluateRanks. cbn [ranks]. rewrite <- advance_assoc.
    split;[intros <-;eauto|intros [? [<- <-]];reflexivity].
  - apply one_exact.
Qed.

(* Sequential accumulation over the actual integer selector. *)
Require Import Spans RankLaws.
Open Scope Z_scope.
Fixpoint accumulatePrefix (s:spans) n :=
  match n with
  | O => 0
  | S k => accumulatePrefix s k + selectZ s (Z.of_nat k) end.
Lemma twice_prefix lo hi n :
  Z.of_nat n <= Spans.width (lo,hi) ->
  2 * accumulatePrefix [(lo,hi)] n = Z.of_nat n * (2*lo + Z.of_nat n - 1).
Proof.
  induction n as [|n IH];[reflexivity|].
  intros B. rewrite Nat2Z.inj_succ in B. specialize (IH ltac:(lia)).
  cbn [accumulatePrefix selectZ fst]. rewrite Nat2Z.inj_succ.
  assert (E:(Z.of_nat n <? Spans.width (lo,hi)) = true) by (apply Z.ltb_lt;lia).
  rewrite E. nia.
Qed.
Theorem progression_exact lo hi :
  progression lo (Spans.width (lo,hi)) =
  accumulatePrefix [(lo,hi)] (Z.to_nat (sizeZ [(lo,hi)])).
Proof.
  assert (H:Z.of_nat (Z.to_nat (sizeZ [(lo,hi)])) = Spans.width (lo,hi)).
  { cbn [sizeZ]. unfold Spans.width. lia. }
  pose proof (twice_prefix lo hi (Z.to_nat (sizeZ [(lo,hi)])) ltac:(lia)) as T.
  rewrite H in T. unfold progression. rewrite <- T,Z.mul_comm,Z.div_mul;lia.
Qed.

Require Import Kakoi Runtime ModuleCheck Schema Values Permissions CreditLaws.
Theorem parameter_credits_exact h b :
  inputsFunded h b = true <->
  forall p, In p (parameterScope (SourceTypes.formals h)) ->
    Forall (sufficient (costFrom (index (snd p)) b)) (limits (info (localType (snd p)))).
Proof.
  unfold inputsFunded. rewrite forallb_forall. setoid_rewrite credits_exact. reflexivity.
Qed.
Theorem read_fact_erasure f x i t m v u flow :
  (exists r, In r (limits (info t)) /\ Runtime.kind r = ReadLimit) ->
  (0 < fst (costFrom i (emit f (Back 0))))%Z ->
  afterReads f [[(x,Bind i t m v u flow)]] = [[(x,Local i t m None)]].
Proof.
  intros [r [I R]] H.
  assert (E:existsb (fun q => match Runtime.kind q with
    | ReadLimit => true | _ => false end) (limits (info t)) = true).
  { apply existsb_exists. exists r. split;[auto|now rewrite R]. }
  cbn [afterReads map snd fst localType index mutable].
  apply Z.ltb_lt in H. now rewrite E,H.
Qed.

(* A successful refinement must have checked both normal predecessors.
   The generated continuation selects the corresponding checked code. *)
Theorem alternatives_exact walk cur env rest original b :
  (exists f, onAlternatives walk cur env rest original = Accepted f /\ emit f = b) <->
  cause original = MissingEvidence /\
  exists branches yes no,
    splitExit cur = Some branches /\
    walk (afterReads cur (trueExit branches)) (allocated cur) rest = Accepted yes /\
    walk (afterReads cur (falseExit branches)) (allocated yes) rest = Accepted no /\
    b = (fun k => splitCode branches (emit yes k) (emit no k)).
Proof.
  split.
  - intros [f [H <-]]. unfold onAlternatives in H.
    destruct (cause original);try discriminate.
    destruct (splitExit cur) as [branches|] eqn:F;[|discriminate].
    destruct (walk _ _ _) as [y|e] eqn:Y.
    + destruct (walk (afterReads cur (falseExit branches)) (allocated y) rest) as [n|] eqn:N;inversion H;subst.
      split;auto. exists branches,y,n. repeat split;try assumption.
    + destruct (walk (afterReads cur (falseExit branches)) (allocated cur) rest) as [n|a];try discriminate.
      destruct (cause e);try discriminate. destruct (cause a);try discriminate.
      destruct (sameSites _ _);[destruct (sameSites _ _)|];discriminate.
  - intros [C [branches [y [n [F [Y [N ->]]]]]]].
    unfold onAlternatives. rewrite C,F,Y,N. eexists;split;reflexivity.
Qed.
