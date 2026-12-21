(* Normalized event counts over length-n words approach p/q.
   All inequalities are in natural numbers. No axiom for real numbers
   or infinite probability spaces is used. *)
From Coq Require Import Arith Lia.
Definition tendsFromBelow (counts:nat -> nat) w p q :=
  0 < w /\ 0 < q /\ forall k, exists N, forall n, N <= n ->
    counts n * q <= w^n * p /\
    k * (w^n * p - counts n * q) < w^n * q.
Lemma bernoulli_count m w n : m < w -> n * m^n <= m * w^n.
Proof.
  intro L. induction n as [|n I];[cbn;lia|].
  assert (P:m^n <= w^n) by (apply Nat.pow_le_mono_l;lia).
  cbn [Nat.pow]. replace (S n * (m*m^n)) with (m * (n*m^n + m^n)) by ring.
  apply Nat.mul_le_mono_l. nia.
Qed.
Lemma rejection_vanishes m w k n : m < w -> k*m < n -> k*m^n < w^n.
Proof.
  intros L N. destruct (Nat.eq_dec (m^n) 0) as [Z|P].
  - rewrite Z,Nat.mul_0_r. apply Nat.neq_0_lt_0,Nat.pow_nonzero;lia.
  - assert (Q:0<m) by (destruct n;[lia|cbn [Nat.pow] in P;nia]).
    apply Nat.mul_lt_mono_pos_l with (p:=m);[exact Q|].
    rewrite Nat.mul_assoc,Nat.mul_comm with (n:=m) (m:=k).
    eapply Nat.lt_le_trans;[|apply bernoulli_count;exact L].
    apply Nat.mul_lt_mono_pos_r;lia.
Qed.
Theorem exact_count_limit counts m w p q :
  m < w -> p <= q -> 0 < q ->
  (forall n, counts n * q + m^n * p = w^n * p) ->
  tendsFromBelow counts w p q.
Proof.
  intros L P Q E. split;[lia|split;[exact Q|]]. intro k.
  exists (S (k*m)). intros n N. rewrite <- E. split;[lia|].
  rewrite Nat.add_comm,Nat.add_sub,Nat.mul_assoc.
  eapply Nat.le_lt_trans with (m:=k*m^n*q).
  - now apply Nat.mul_le_mono_l.
  - apply Nat.mul_lt_mono_pos_r;[exact Q|]. apply rejection_vanishes;lia.
Qed.
