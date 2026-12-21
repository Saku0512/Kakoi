(* A specification of order via ordinary lists. No implementation of
   iteration needs to construct the lists used in these statements. *)
From Coq Require Import List Bool Lia ZArith.
Require Import Kakoi Language Spans ModuleCheck.
Import ListNotations.
Open Scope Z_scope.

Lemma seq_at start len n : (n < len)%nat ->
  nth_error (seq start len) n = Some (start+n)%nat.
Proof.
  revert start len. induction n;intros start [|len] H;try lia.
  - cbn. f_equal. lia.
  - cbn. rewrite IHn by lia. f_equal. lia.
Qed.
Theorem select_nth s i : 0 <= i < sizeZ s ->
  nth_error (expandZ s) (Z.to_nat i) = Some (selectZ s i).
Proof.
  revert i. induction s as [|p tail IH];intros i H;cbn [sizeZ] in H;[lia|].
  pose proof (width_ok p). cbn [expandZ flat_map selectZ]. fold (expandZ tail).
  destruct (i <? width p) eqn:E.
  - apply Z.ltb_lt in E. rewrite nth_error_app1 by (rewrite length_map,length_seq;lia).
    rewrite nth_error_map,seq_at by lia. cbn [option_map Nat.add].
    rewrite Z2Nat.id by lia. reflexivity.
  - apply Z.ltb_ge in E. rewrite nth_error_app2 by (rewrite length_map,length_seq;lia).
    rewrite length_map,length_seq,<- Z2Nat.inj_sub by lia. apply IH;lia.
Qed.

Definition ranks start n := map (fun j => start + Z.of_nat j) (seq 0 n).
Lemma ranks_add start m n :
  ranks start (m+n) = ranks start m ++ ranks (start + Z.of_nat m) n.
Proof.
  unfold ranks. rewrite seq_app,map_app. f_equal. cbn [Nat.add].
  assert (forall i, map (fun j => start + Z.of_nat j) (seq (m+i) n) =
       map (fun j => start + Z.of_nat m + Z.of_nat j) (seq i n)).
  { clear. induction n;intro i;[reflexivity|]. cbn [seq map].
    f_equal;[lia|]. replace (S (m+i)) with (m+S i)%nat by lia. apply IHn. }
  specialize (H 0%nat). now rewrite Nat.add_0_r in H.
Qed.
Lemma singleton_rank i : ranks i 1 = [i].
Proof. unfold ranks. cbn. now rewrite Z.add_0_r. Qed.

(* Administrative sequence nodes preserve the concatenation of both
   sublists. A leaf records one invocation, regardless of its body. *)
Inductive expansion (body:Z -> statement) : statement -> list Z -> Prop :=
| OneRank i : expansion body (body i) [i]
| JoinRanks x y xs ys : expansion body x xs -> expansion body y ys ->
    expansion body (Sequence x y) (xs ++ ys)
| OpenRanks f xs : expansion body (f tt) xs -> expansion body (Deferred f) xs.
Theorem segment_order n i body :
  expansion body (segment n i body) (ranks i (Pos.to_nat n)).
Proof.
  revert i. induction n;intro i;cbn [segment].
  - replace (Pos.to_nat (xI n)) with (Pos.to_nat n + (Pos.to_nat n + 1))%nat by lia.
    rewrite ranks_add,ranks_add,singleton_rank.
    replace (Z.of_nat (Pos.to_nat n)) with (Zpos n) by lia.
    replace (i+Zpos n+Zpos n) with (i+2*Zpos n) by lia.
    apply OpenRanks,JoinRanks;[apply IHn|apply JoinRanks;[apply IHn|constructor]].
  - replace (Pos.to_nat (xO n)) with (Pos.to_nat n + Pos.to_nat n)%nat by lia.
    rewrite ranks_add. replace (Z.of_nat (Pos.to_nat n)) with (Zpos n) by lia.
    apply OpenRanks,JoinRanks;apply IHn.
  - rewrite singleton_rank. constructor.
Qed.

Theorem rank_enumeration s :
  map (selectZ s) (ranks 0 (Z.to_nat (sizeZ s))) = expandZ s.
Proof.
  unfold ranks. rewrite map_map. apply nth_error_ext.
  intro n. destruct (lt_dec n (Z.to_nat (sizeZ s))) as [L|L].
  - rewrite nth_error_map,seq_at by assumption.
    cbn [option_map Nat.add Z.add]. rewrite <- (Nat2Z.id n) at 2.
    symmetry. apply select_nth. lia.
  - transitivity (@None Z);[apply nth_error_None;rewrite length_map,length_seq;lia|].
    symmetry. apply nth_error_None. rewrite <- (cardinality_exact s),Nat2Z.id in L. lia.
Qed.
