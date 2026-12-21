(* A word accepted by the complete-block sampler must give exactly
   the datum chosen by the source generator. Entropy is a stream of
   accepted words. Its probability law is an external premise. *)
From Coq Require Import List Arith ZArith Lia.
Require Import Kakoi Domains Runtime Actions Calls Language Probability Sampling
  Spans ModuleCheck RankLaws Rules Schema.
Import ListNotations.
Open Scope nat_scope.
Definition realizes (xs:list datum) (g:nat -> datum) :=
  forall i, choose xs i = Some (g i).
Lemma list_realizes x xs : realizes (x::xs) (drawList x xs).
Proof.
  intro i. unfold choose,drawList. rewrite nth_error_nth' with (d:=x).
  - reflexivity.
  - apply Nat.mod_upper_bound. discriminate.
Qed.
Lemma span_realizes s : (0 < sizeZ s)%Z ->
  realizes (map Int (expandZ s)) (fun i => Int (sampleZ s i)).
Proof.
  intros H i. unfold choose,sampleZ. rewrite length_map,nth_error_map.
  pose proof (cardinality_exact s) as E.
  replace (Z.of_nat i mod sizeZ s)%Z with (Z.of_nat (i mod length (expandZ s)))
    by (rewrite Nat2Z.inj_mod,E;reflexivity).
  pose proof (Nat.mod_upper_bound i (length (expandZ s)) ltac:(lia)).
  rewrite (select_nth s (Z.of_nat (i mod length (expandZ s))) ltac:(lia))
    || (rewrite <- (Nat2Z.id (i mod length (expandZ s))) at 1;
        rewrite select_nth by lia). reflexivity.
Qed.
Definition distribution d :=
  match plainSpan d with
  | Some s => Some (map Int (expandZ s))
  | None => ticketsOf d end.
Theorem generated_tickets d e : drawOf d = Some e ->
  exists xs g, distribution d = Some xs /\ xs <> [] /\
               erase e = GenerateValue g /\ realizes xs g.
Proof.
  unfold drawOf,distribution. destruct (plainSpan d) as [s|].
  - destruct (0 <? sizeZ s)%Z eqn:E;[|discriminate].
    apply Z.ltb_lt in E. inversion 1;subst.
    eexists _,(fun i => Int (sampleZ s i)). split;[reflexivity|].
    split;[|split;[reflexivity|now apply span_realizes]].
    intro K. apply (f_equal (@length datum)) in K. rewrite length_map in K.
    pose proof (cardinality_exact s);cbn in K;lia.
  - destruct (ticketsOf d) as [[|x xs]|];try discriminate.
    unfold listLottery. generalize (drawList_ok (kind d) x xs). destruct (forallb _ _);intro P;[|discriminate].
    inversion 1;subst. exists (x::xs),(drawList x xs). repeat split;try discriminate.
    apply list_realizes.
Qed.
Definition generatedAttempt (g:nat -> datum) n width i :=
  if i <? limit width n then Some (g i) else None.
Theorem equal_blocks xs g width : xs <> [] -> realizes xs g ->
  map (generatedAttempt g (length xs) width) (seq 0 width) =
  copies (width / length xs) (map Some xs) ++ repeat None (width mod length xs).
Proof.
  intros H R. rewrite <- unbiased_attempt by assumption. apply map_ext.
  intro i. unfold generatedAttempt,attempt. now rewrite R.
Qed.
Theorem accepted_word xs g width i v w m vs :
  realizes xs g -> entropy w 0 = i -> attempt xs width i = Some v ->
  stepOp (Generate g) (Frame m vs w) = ok (Frame m (plain v::vs) (consume w)).
Proof.
  intros R E. unfold attempt. destruct (_ <? _);[|discriminate].
  rewrite R. inversion 1;subst. reflexivity.
Qed.
