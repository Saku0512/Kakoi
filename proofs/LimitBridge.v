From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Probability Sampling Schema DrawLaws DraftChoices.
Import ListNotations.
Require Import DraftLimits SamplingBridge.

Lemma partitions xs w : tally xs w anyValue + misses xs w = w.
Proof.
  unfold tally,misses. rewrite <- (length_seq w 0) at 4.
  generalize (seq 0 w). intro us. induction us as [|u us I];[reflexivity|].
  cbn [map filter length]. destruct (attempt xs w u);cbn [passes anyValue length];lia.
Qed.
Lemma no_sample_count xs w n :
  streamCount xs w n anyValue + misses xs w ^ n = w ^ n.
Proof.
  induction n as [|n I];[reflexivity|]. rewrite stream_recurrence,stream_cardinality.
  cbn [Nat.pow]. rewrite <- Nat.add_assoc,<- Nat.mul_add_distr_l,I.
  rewrite <- Nat.mul_add_distr_r,partitions. reflexivity.
Qed.
Theorem limiting_distribution xs w event :
  tickets xs <> [] -> length (tickets xs) <= w ->
  tendsFromBelow (fun n => streamCount (tickets xs) w n event) w
    (weightOf event (weighted xs)) (weightOf anyValue (weighted xs)).
Proof.
  intros N W. pose proof (weighted_chance xs event w N W) as [P [Q E]].
  eapply exact_count_limit with (m:=misses (tickets xs) w).
  - pose proof (partitions (tickets xs) w). lia.
  - rewrite total_weight,<- weight_matches. apply filter_length_le.
  - exact Q.
  - intros [|n].
    + reflexivity.
    + pose proof (retry_chance xs event w n N W) as [_ [_ R]]. rewrite R.
      rewrite <- Nat.mul_add_distr_r,no_sample_count. reflexivity.
Qed.
