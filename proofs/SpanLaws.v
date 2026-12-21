(* Extensional correctness of the interval operations. No enumeration,
   machine-word bound or cardinality assumption enters these laws. *)
From Coq Require Import List ZArith Bool Lia.
Require Import Spans.
Import ListNotations.
Open Scope Z_scope.

Definition nonemptySpans (s:spans) := Forall (fun p => fst p <= snd p) s.
Lemma in_head z a b s :
  inclZ z ((a,b)::s) = true <-> a <= z <= b \/ inclZ z s = true.
Proof. cbn [inclZ existsb fst snd]. rewrite orb_true_iff,andb_true_iff,!Z.leb_le. reflexivity. Qed.
Lemma in_interval z a b :
  inclZ z (interval a b) = true <-> a <= z <= b.
Proof.
  unfold interval. destruct (a <=? b) eqn:H.
  - rewrite in_head. cbn. intuition discriminate.
  - apply Z.leb_gt in H. cbn. split;[discriminate|lia].
Qed.
Lemma in_concat z s t :
  inclZ z (s++t) = true <-> inclZ z s = true \/ inclZ z t = true.
Proof. unfold inclZ. rewrite existsb_app,orb_true_iff. tauto. Qed.
Lemma in_insert z a b s : a <= b -> nonemptySpans s ->
  (inclZ z (insertZ a b s) = true <-> a <= z <= b \/ inclZ z s = true).
Proof.
  revert a b. induction s as [|[c d] s IH];intros a b H N.
  - cbn [insertZ]. rewrite in_interval. cbn. intuition discriminate.
  - inversion N as [|? ? K R];subst. cbn in K. cbn [insertZ].
    destruct (b+1 <? c) eqn:C;[apply in_head|].
    destruct (d+1 <? a) eqn:D.
    + rewrite !in_head,IH by assumption. tauto.
    + apply Z.ltb_ge in C,D. rewrite (IH (Z.min a c) (Z.max b d) ltac:(lia) R),in_head. intuition lia.
Qed.
Lemma insert_nonempty a b s : a <= b -> nonemptySpans s -> nonemptySpans (insertZ a b s).
Proof.
  intros H U. revert a b H. induction U as [|[m n] v V W J];intros a b P;cbn [insertZ].
  - unfold interval. rewrite (proj2 (Z.leb_le _ _) P). constructor;[exact P|constructor].
  - cbn in V. destruct (_ <? _);[constructor;[exact P|constructor;assumption]|].
    destruct (_ <? _);[constructor;[exact V|apply J;auto]|apply J;lia].
Qed.
Lemma union_nonempty x y : nonemptySpans x -> nonemptySpans y -> nonemptySpans (unionZ x y).
Proof.
  intros X Y. induction X as [|[a b] x H S IH];[exact Y|].
  cbn [unionZ fold_right fst snd]. apply insert_nonempty;assumption.
Qed.
Theorem union_exact z x y : nonemptySpans x -> nonemptySpans y ->
  (inclZ z (unionZ x y) = true <-> inclZ z x = true \/ inclZ z y = true).
Proof.
  intros X Y. induction X as [|[a b] s H S IH].
  - cbn. intuition discriminate.
  - cbn [unionZ fold_right fst snd]. cbn in H. fold (unionZ s y).
    rewrite (in_insert z a b _ H (union_nonempty s y S Y)),in_head,IH. tauto.
Qed.
Lemma one_intersection z a b y :
  inclZ z (flat_map (fun q => interval (Z.max a (fst q)) (Z.min b (snd q))) y) = true
  <-> a <= z <= b /\ inclZ z y = true.
Proof.
  induction y as [|[c d] y IH];[cbn;intuition discriminate|].
  cbn [flat_map fst snd]. rewrite in_concat,in_interval,in_head,IH. intuition lia.
Qed.
Theorem intersection_exact z x y :
  inclZ z (interZ x y) = true <-> inclZ z x = true /\ inclZ z y = true.
Proof.
  induction x as [|[a b] x IH];[cbn;intuition discriminate|].
  cbn [interZ flat_map fst snd]. fold (interZ x y).
  rewrite in_concat,one_intersection,in_head,IH. tauto.
Qed.
Lemma in_subtract z a b x :
  inclZ z (subtractZ (a,b) x) = true <-> inclZ z x = true /\ ~ (a <= z <= b).
Proof.
  induction x as [|[c d] x IH];[cbn;intuition discriminate|].
  cbn [subtractZ flat_map fst snd]. fold (subtractZ (a,b) x).
  rewrite !in_concat,!in_interval,in_head,IH. intuition lia.
Qed.
Theorem difference_exact z x y :
  inclZ z (diffZ x y) = true <-> inclZ z x = true /\ inclZ z y = false.
Proof.
  induction y as [|[a b] y IH];[cbn;tauto|].
  cbn [diffZ fold_right]. fold (diffZ x y). rewrite in_subtract,IH.
  rewrite <- !not_true_iff_false,in_head. tauto.
Qed.
