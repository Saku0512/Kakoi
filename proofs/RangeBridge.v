From Coq Require Import List ZArith Bool Lia.
Require Import Kakoi Domains Spans SpanLaws Paths ModuleCheck Schema SourceTypes DraftRanges.
Import ListNotations.
Open Scope Z_scope.
Lemma stride_correct a b k z : 0 < k ->
  (inclZ z (strideZ a b k) = true <-> progression a b k z).
Proof.
  intro K. unfold strideZ,progression. destruct (k =? 1) eqn:O.
  - apply Z.eqb_eq in O. rewrite in_interval,O. split;[intros H;split;[lia|exists (z-a);lia]|].
    intros [U [n [N E]]];lia.
  - unfold inclZ. rewrite existsb_exists. split.
    + intros [p [I H]]. apply in_map_iff in I as [i [<- I]].
      apply in_seq in I. cbn [fst snd] in H. rewrite andb_true_iff,!Z.leb_le in H.
      assert (L:Z.of_nat i <= (b-a)/k) by lia.
      pose proof (Z.div_mod (b-a) k ltac:(lia)). pose proof (Z.mod_pos_bound (b-a) k K). split;[nia|exists (Z.of_nat i);lia].
    + intros [B [n [N E]]]. exists (z,z). split.
      * apply in_map_iff. exists (Z.to_nat n).
        split;[rewrite Z2Nat.id by lia;subst;reflexivity|].
        assert (L:n <= (b-a)/k) by (apply Z.div_le_lower_bound;nia).
        apply in_seq. lia.
      * cbn [fst snd]. rewrite Z.leb_refl. auto.
Qed.
Lemma ordered_stride a b k : nonemptySpans (strideZ a b k).
Proof.
  unfold nonemptySpans,strideZ,interval. destruct (k =? 1).
  - destruct (a <=? b) eqn:C;[constructor;[apply Z.leb_le,C|constructor]|constructor].
  - rewrite Forall_forall. intros p H. apply in_map_iff in H as [x [<- _]]. cbn. lia.
Qed.
Definition asSpan a upper k := Span (Some (Int a)) (option_map Int upper) true true k.
Lemma inferred_upper low high a upper k :
  intSpan (Finite [(low,high)]) (asSpan a upper k) =
  Some (strideZ a (match upper with Some b => b | None => high end) k).
Proof. destruct upper;reflexivity. Qed.
Theorem clipped_exact low high a upper k z :
  0 < k -> (plainSpan (constrain (simple (Finite [(low,high)])) [asSpan a upper k]) <>
    None /\ forall xs,
      plainSpan (constrain (simple (Finite [(low,high)])) [asSpan a upper k]) = Some xs ->
      (inclZ z xs = true <-> withinType low high a upper k z)).
Proof.
  intros K. unfold constrain,baseConstraint. cbn [simple kind info integralTy traverse].
  rewrite inferred_upper. cbn [fold_right defaults Opt extra plainSpan info kind].
  split;[discriminate|]. intros xs H. injection H as H;subst.
  change (inclZ z (interZ [(low,high)] (unionZ (strideZ a (match upper with Some b => b | None => high end) k) [])) = true <-> withinType low high a upper k z).
  rewrite intersection_exact,union_exact by (try apply ordered_stride;constructor).
  rewrite stride_correct by assumption. rewrite in_head. unfold withinType.
  change (inclZ z [] = true) with (false = true). intuition discriminate.
Qed.

Lemma prefix_correct xs ys : prefix xs ys = true <-> startsWith xs ys.
Proof. apply prefix_exact. Qed.
Lemma suffix_correct xs ys : prefix (rev xs) (rev ys) = true <-> endsWith xs ys.
Proof.
  rewrite prefix_exact. split.
  - intros [zs E]. exists (rev zs). apply (f_equal (@rev nat)) in E.
    now rewrite rev_app_distr,!rev_involutive in E.
  - intros [zs ->]. rewrite rev_app_distr. eauto.
Qed.
Theorem contains_correct xs ys : containsText xs ys = true <-> containsPart xs ys.
Proof.
  unfold containsPart. induction ys as [|v ys IH];cbn [containsText];rewrite orb_true_iff,prefix_exact.
  - split.
    + intros [[tail E]|H];[exists [],tail;exact E|discriminate].
    + intros [[|x l] [r E]];[left;exists r;auto|discriminate].
  - rewrite IH. split.
    + intros [[t E]|[l [r E]]].
      * exists [],t;auto.
      * exists (v::l),r. now rewrite E.
    + intros [[|x l] [r E]];[left;exists r;auto|].
      right. exists l,r. now inversion E.
Qed.
Theorem product_exact {A} (xs:list A) n ys :
  In ys (product xs n) <-> List.length ys = n /\ Forall (fun y => In y xs) ys.
Proof.
  revert ys. induction n as [|n IH];intros [|y ys];cbn [product In List.length].
  - intuition.
  - intuition discriminate.
  - rewrite in_flat_map. split;[intros [a [_ H]];apply in_map_iff in H as [? [H _]];discriminate|intuition discriminate].
  - rewrite in_flat_map. split.
    + intros [a [I H]]. apply in_map_iff in H as [l [E M]]. inversion E;subst.
      apply IH in M as [N F]. auto.
    + intros [E F]. inversion F;subst. exists y. split;auto. apply in_map,IH. auto.
Qed.
Definition requirement (f:filterRule) (v:datum) := snd (fst (fst f)) v = true.
Theorem combined_conditions fs v :
  forallb (fun f:filterRule => snd (fst (fst f)) v) fs = true <->
  allConditions (map requirement fs) v.
Proof.
  rewrite forallb_forall. unfold allConditions. split.
  - intros H P I. apply in_map_iff in I as [f [<- F]]. apply H,F.
  - intros H f I. exact (H (requirement f) (in_map requirement _ _ I)).
Qed.

Example inherited_upper :
  intSpan (Finite [(0,255)]) (Span (Some (Int 250)) None true true 1) = Some [(250,255)].
Proof. vm_compute. reflexivity. Qed.

Definition clauseSpan c :=
  Span (option_map Int (leftEnd c)) (option_map Int (rightEnd c))
       (includeLeft c) (includeRight c) (stepSize c).
Definition strideOf lo hi c := strideZ (origin lo c) (ceiling hi c) (stepSize c).
Lemma clauses_lowered lo hi cs :
  traverse (intSpan (Finite [(lo,hi)])) (map clauseSpan cs) = Some (map (strideOf lo hi) cs).
Proof.
  induction cs as [|[a b l h k] cs I];[reflexivity|].
  cbn [map traverse]. rewrite I. destruct a,b;reflexivity.
Qed.
Lemma clauses_well_formed lo hi cs :
  nonemptySpans (fold_right unionZ [] (map (strideOf lo hi) cs)).
Proof. induction cs;[constructor|apply union_nonempty;[apply ordered_stride|assumption]]. Qed.
Lemma either_clause lo hi cs z : Forall (fun c => 0 < stepSize c) cs ->
  (inclZ z (fold_right unionZ [] (map (strideOf lo hi) cs)) = true <->
   exists c, In c cs /\ alternative lo hi c z).
Proof.
  induction 1 as [|x cs X T I].
  - split;[discriminate|intros [? [[] _]]].
  - cbn [map fold_right In]. rewrite union_exact by (apply ordered_stride || apply clauses_well_formed).
    unfold strideOf at 1. rewrite stride_correct by assumption. rewrite I.
    unfold alternative. split.
    + intros [P|[c [C P]]];[exists x|exists c];auto.
    + intros [c [[<-|C] P]];[left;auto|right;eauto].
Qed.
Theorem all_clauses_exact lo hi cs : Forall (fun c => 0 < stepSize c) cs ->
  exists xs, plainSpan (constrain (simple (Finite [(lo,hi)])) (map clauseSpan cs)) = Some xs /\
             forall z, inclZ z xs = true <-> DraftRanges.alternatives lo hi cs z.
Proof.
  intro P. unfold constrain,baseConstraint. cbn [simple kind info integralTy].
  rewrite clauses_lowered. eexists. split;[reflexivity|]. intro z.
  rewrite intersection_exact,either_clause by assumption. rewrite in_head.
  change (inclZ z [] = true) with (false = true). unfold DraftRanges.alternatives. intuition discriminate.
Qed.
