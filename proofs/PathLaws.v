(* Rights on a selected temporary coincide with rights at the complete
   original path. Timers can restrict the lifetime but add no read. *)
From Coq Require Import List Bool Arith.
Require Import Kakoi Domains Effects Paths Runtime Actions.
Import ListNotations.
Lemma borrow_live m vs w x p : m x = Occupied p -> alive w p = true ->
  stepOp (Borrow x) (Frame m vs w) = ok (Frame m (p::vs) w).
Proof. intros H A. cbn [stepOp]. now rewrite H,A. Qed.
Lemma selected_gather i p v path :
  gather due path (rows (selectItem i p v)) = gather due (i::path) (rows p).
Proof.
  unfold selectItem. cbn [rows]. unfold gather.
  remember (rows p) as xs. clear Heqxs.
  assert (T : forall xs, overlaps path (timer xs) = true).
  { intros. unfold overlaps. destruct path;reflexivity. }
  cbn [filter]. rewrite T. cbn [flat_map timer due app].
  induction xs as [|[loc o d] xs IH];[reflexivity|].
  destruct loc as [|j js].
  - assert (A : forall c, overlaps c (Entry [] o d) = true) by (destruct c;reflexivity).
    cbn [filter inside atPath map relocate tl]. rewrite !A. cbn [flat_map app]. now rewrite IH.
  - cbn [filter inside atPath]. unfold overlaps at 1 2.
    cbn [prefix atPath]. rewrite (Nat.eqb_sym j i).
    destruct (i =? j);cbn [map filter andb orb relocate tl atPath flat_map due];
      fold (overlaps path (Entry js o d));try exact IH.
    unfold overlaps in *. cbn [atPath] in *. destruct (prefix path js || prefix js path);[cbn [flat_map];now rewrite IH|exact IH].
Qed.
Fixpoint descend path p :=
  match path with [] => p | i::rest => descend rest (selectItem i p Unit) end.
Theorem chain_gather path p :
  gather due [] (rows (descend path p)) = gather due path (rows p).
Proof.
  revert p. induction path;intro p;[reflexivity|].
  cbn [descend]. rewrite IHpath. apply selected_gather.
Qed.
Theorem chain_spends path p q w t :
  observe w (descend path p) = ok (q,t) ->
  forall i, let requested := exists e, In e (rows p) /\ affected path e /\ In i (due e) in
    (requested -> balances w i = S (balances t i)) /\
    (~requested -> balances w i = balances t i).
Proof.
  intro H. apply observation_spends in H as [_ [_ D]]. intro i.
  specialize (D i). rewrite chain_gather,gather_exact in D. exact D.
Qed.
