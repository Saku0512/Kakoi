From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Probability Sampling Schema DrawLaws DraftChoices.
Import ListNotations.
Open Scope nat_scope.
Lemma chosen_ticket xs u x : xs <> [] ->
  (choose xs u = Some x <-> ticket xs u x).
Proof.
  intros H. assert (N:length xs <> 0) by (destruct xs;cbn;congruence).
  unfold choose,ticket. split.
  - intro E. exists (u / length xs),(u mod length xs).
    split;[rewrite Nat.mul_comm;apply Nat.div_mod,N|exact E].
  - intros [q [j [-> J]]]. rewrite Nat.add_comm,Nat.Div0.mod_add,Nat.mod_small;auto.
    apply nth_error_Some;congruence.
Qed.
Lemma cut_exact xs w u :
  xs <> [] -> (attempt xs w u = None <-> unused w (length xs) u).
Proof.
  intro N. assert (L:length xs <> 0) by (destruct xs;cbn;congruence).
  assert (D:w = limit w (length xs) + w mod length xs)
    by (unfold limit;rewrite Nat.mul_comm;apply Nat.div_mod,L).
  unfold attempt,unused. destruct (_ <? _) eqn:A.
  - apply Nat.ltb_lt in A. split;[|lia]. unfold choose. rewrite nth_error_None.
    pose proof (Nat.mod_upper_bound u _ L). lia.
  - apply Nat.ltb_ge in A;lia || intuition lia.
Qed.
Theorem sample_exact xs w words x tail : xs <> [] ->
  (drawFrom xs w words = Some (x,tail) <-> samples xs w words x tail).
Proof.
  intros N. split.
  - induction words as [|u us IH];cbn [drawFrom];[discriminate|].
    destruct (attempt _ _ _) eqn:A.
    + inversion 1;subst. apply Hit.
      * rewrite <- cut_exact by assumption. congruence.
      * apply chosen_ticket;[assumption|]. unfold attempt in A. destruct (_ <? _);congruence.
    + intro E. apply Retry;[apply cut_exact;auto|apply IH,E].
  - induction 1;cbn [drawFrom].
    + apply (proj2 (chosen_ticket _ _ _ N)) in H0.
      rewrite <- cut_exact in H by assumption. unfold attempt in *.
      destruct (_ <? _);[now rewrite H0|contradiction].
    + rewrite (proj2 (cut_exact _ _ _ N) H). exact IHsamples.
Qed.

(* Count words giving the event in the first trial, conditioned on
   acceptance. The ratio is specified by multiplication in N. *)
Definition passes (f:datum -> bool) (x:option datum) :=
  match x with None => false | Some v => f v end.
Definition tally xs width event :=
  length (filter (passes event) (map (attempt xs width) (seq 0 width))).
Lemma trial_count xs w event : xs <> [] ->
  tally xs w event = w / length xs * length (filter event xs).
Proof.
  intro N. unfold tally. rewrite unbiased_attempt by assumption.
  assert (Z:forall n, filter (passes event) (repeat None n) = []) by
    (induction n;cbn;congruence).
  assert (S:forall ys, filter (passes event) (map Some ys) = map Some (filter event ys)).
  { induction ys;[reflexivity|]. cbn. destruct (event a);cbn;congruence. }
  rewrite filter_app,copies_filter,Z,app_nil_r,copies_length,S,length_map. reflexivity.
Qed.
Definition weighted (xs:list (datum*positive)) :=
  map (fun p => (fst p,Pos.to_nat (snd p))) xs.
Lemma weight_matches xs event :
  length (filter event (tickets xs)) = weightOf event (weighted xs).
Proof. rewrite ticket_law. induction xs as [|[v p] xs IH];cbn [weighted map eventWeight weightOf fst snd];auto. Qed.
Definition anyValue := fun _ : datum => true.
Lemma total_weight xs : weightOf anyValue (weighted xs) = length (tickets xs).
Proof. rewrite <- weight_matches. generalize (tickets xs). induction l;cbn;auto. Qed.
Theorem weighted_chance xs event w : tickets xs <> [] -> length (tickets xs) <= w ->
  oddsRatio (tally (tickets xs) w event) (tally (tickets xs) w anyValue)
            (weightOf event (weighted xs)) (weightOf anyValue (weighted xs)).
Proof.
  intros N W. assert (L:0<length (tickets xs)) by (destruct (tickets xs);cbn;congruence || lia).
  assert (B:0<w / length (tickets xs)) by (apply Nat.div_str_pos;lia).
  unfold oddsRatio. rewrite !trial_count by auto. rewrite !weight_matches,total_weight. split;[nia|split;[lia|ring]].
Qed.

(* All streams of exactly n independent words. Include unused suffixes
   when the first successful word occurs before the end of the stream. *)
Fixpoint streams width n :=
  match n with
  | 0 => [[]]
  | S k => flat_map (fun word => map (cons word) (streams width k)) (seq 0 width) end.
Definition returnsEvent xs width event words :=
  match drawFrom xs width words with Some (x,_) => event x | None => false end.
Definition streamCount xs width n event :=
  length (filter (returnsEvent xs width event) (streams width n)).
Definition misses xs width :=
  length (filter (fun u => match attempt xs width u with None => true | _ => false end) (seq 0 width)).
Lemma stream_recurrence xs w n event :
  streamCount xs w (S n) event =
  tally xs w event * length (streams w n) + misses xs w * streamCount xs w n event.
Proof.
  unfold streamCount,tally,misses. cbn [streams].
  generalize (seq 0 w). intro us. induction us as [|u us IH];[reflexivity|].
  cbn [flat_map map filter]. rewrite filter_app,length_app,IH.
  assert (C:length (filter (returnsEvent xs w event) (map (cons u) (streams w n))) =
    match attempt xs w u with
    | Some x => if event x then length (streams w n) else 0
    | None => length (filter (returnsEvent xs w event) (streams w n)) end).
  { generalize (streams w n). intro words. induction words as [|v vs I].
    - destruct (attempt _ _ _);[destruct (event d)|];reflexivity.
    - cbn [map filter]. unfold returnsEvent at 1. cbn [drawFrom].
      destruct (attempt _ _ _) as [x|].
      + destruct (event x);cbn [length];congruence.
      + fold (returnsEvent xs w event v). destruct (returnsEvent xs w event v);cbn [length];congruence. }
  rewrite C. destruct (attempt xs w u) as [x|];cbn [passes];[destruct (event x)|];cbn [length];ring.
Qed.
Lemma stream_cardinality w n : length (streams w n) = w^n.
Proof.
  induction n as [|n IH];[reflexivity|]. cbn [streams Nat.pow]. rewrite <- IH.
  assert (C:forall us:list nat, length (flat_map (fun word => map (cons word) (streams w n)) us) = length us * length (streams w n)).
  { induction us;[reflexivity|]. cbn [flat_map length Nat.mul]. now rewrite length_app,length_map,IHus. }
  now rewrite C,length_seq.
Qed.
Theorem retry_chance xs event w n : tickets xs <> [] -> length (tickets xs) <= w ->
  oddsRatio (streamCount (tickets xs) w (S n) event)
            (streamCount (tickets xs) w (S n) anyValue)
            (weightOf event (weighted xs)) (weightOf anyValue (weighted xs)).
Proof.
  intros N W. destruct (weighted_chance xs event w N W) as [A [B C]].
  assert (P:0<w) by (rewrite total_weight in B;lia).
  induction n as [|n IH].
  - rewrite !stream_recurrence.
    assert (E:forall f, streamCount (tickets xs) w 0 f = 0) by reflexivity.
    rewrite !E,stream_cardinality. cbn [Nat.pow]. unfold oddsRatio.
    rewrite !Nat.mul_0_r,!Nat.add_0_r,!Nat.mul_1_r. auto.
  - destruct IH as [D [_ E]]. rewrite (stream_recurrence _ _ (S n) event),(stream_recurrence _ _ (S n) anyValue),stream_cardinality.
    split.
    + apply Nat.lt_lt_add_r. apply Nat.mul_pos_pos;[exact A|].
      apply Nat.neq_0_lt_0,Nat.pow_nonzero;lia.
    + split;[exact B|]. rewrite !Nat.mul_add_distr_r.
      rewrite <- !Nat.mul_assoc,E. f_equal. rewrite (Nat.mul_comm (w^S n) (weightOf anyValue _)).
      rewrite Nat.mul_assoc,C. ring.
Qed.
