(* Height-indexed judgments allow a failure to be interpreted at exactly
   the budget supplied by the caller. All branches can use the full
   remaining height, including both sides of a sequence. *)
From Coq Require Import List Bool String Ascii Arith.
Require Import Literals Recognition Grammar Lexing Escapes Scanning.
Import ListNotations.
Open Scope string_scope.
Fixpoint parses (G:grammar) n p (xs ys:Recognition.input) : Prop :=
  match n with
  | 0 => False
  | S m => match p with
    | Empty => xs = ys
    | Terminal t => exists labels, xs = labels::ys /\ In t labels
    | Link r => parses G m (G r) xs ys
    | Either a b => parses G m a xs ys \/ parses G m b xs ys
    | Then a b => exists zs, parses G m a xs zs /\ parses G m b zs ys
    | Many a => xs = ys \/ exists zs, parses G m a xs zs /\ parses G m (Many a) zs ys
    end end.
Theorem parses_exact G n p xs ys :
  In ys (recognize G n p xs) <-> parses G n p xs ys.
Proof.
  revert p xs ys. induction n as [|n IH];intros p xs ys;[reflexivity|].
  destruct p;cbn [recognize parses].
  - cbn. tauto.
  - destruct xs as [|ts tail];cbn.
    + split;[contradiction|intros [? [H _]];discriminate].
    + destruct in_dec;cbn.
      * split;[intros [->|[]];eauto|intros [? [H _]];inversion H;auto].
      * split;[contradiction|intros [? [H I]];inversion H;subst;contradiction].
  - apply IH.
  - rewrite in_app_iff,!IH. reflexivity.
  - rewrite in_flat_map. setoid_rewrite IH. reflexivity.
  - cbn [In]. rewrite in_flat_map. setoid_rewrite IH. reflexivity.
Qed.
Theorem parses_unbounded G p xs ys :
  (exists n, parses G n p xs ys) <-> derives G p xs ys.
Proof.
  split.
  - intros [n H]. apply parses_exact in H. eapply recognize_sound;eauto.
  - intro H. destruct (recognize_complete H) as [n A].
    exists n. apply parses_exact,A. auto.
Qed.
Lemma byte_count s : List.length (bytes s) = String.length s.
Proof. unfold bytes. rewrite length_map. induction s;cbn;auto. Qed.
Definition tokensOf s ts :=
  exists cs, decoded (bytes s) cs /\ walk (List.length cs) 0 [] false cs = Some ts /\
             Forall (fun t => legal t = true) ts.
Theorem scan_exact s ts : scanFile s = Some ts <-> tokensOf s ts.
Proof.
  unfold scanFile,scalars,tokensOf. split.
  - destruct (decode _ _) as [cs|] eqn:D;[|discriminate].
    destruct (walk _ _ _ _ _) as [xs|] eqn:W;[|discriminate].
    destruct (forallb legal xs) eqn:F;inversion 1;subst.
    exists cs. split;[now apply decode_sound in D|split;[assumption|]].
    apply Forall_forall,forallb_forall,F.
  - intros [cs [D [W F]]]. rewrite (decode_complete _ _ D _ (ltac:(rewrite byte_count;auto))),W.
    rewrite Forall_forall in F. apply (proj2 (forallb_forall legal ts)) in F. now rewrite F.
Qed.
Definition grammarAt n ts := parses draft n (Link "program") (map terminals ts) [].
Theorem recognize_exact n s ts :
  recognizeFile n s = Some ts <-> tokensOf s ts /\ grammarAt n ts.
Proof.
  assert (A:forall xs, accepts draft n (Link "program") (map terminals xs) = true <-> grammarAt n xs).
  { intro xs. unfold accepts,grammarAt. rewrite existsb_exists,<- parses_exact.
    split;[intros [[|u us] [H E]];auto;discriminate|intro H;exists [];auto]. }
  unfold recognizeFile. rewrite <- scan_exact,<- A.
  destruct (scanFile s) as [xs|];[|intuition congruence].
  destruct (accepts _ _ _ _) eqn:E;split;try discriminate;intros H;
    [inversion H;subst;auto| | ];destruct H as [H F];inversion H;subst;congruence.
Qed.
