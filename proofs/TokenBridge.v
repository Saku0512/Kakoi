From Coq Require Import List Bool String Arith Lia.
Require Import DraftText DraftLexemes DraftQuotes DraftTokens Escapes Scanning
  TextBridge LexemeBridge QuoteBridge.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Lemma has_mark s marks : existsb (String.eqb s) marks = true <-> In s marks.
Proof.
  rewrite existsb_exists. split.
  - intros [t [I E]]. now apply String.eqb_eq in E as ->.
  - intro H. exists s. split;auto. now apply String.eqb_eq.
Qed.
Lemma longest_pair a c d :
  (c <? 128) && (d <? 128) && negb ((0 <? a) && (c =? 62)) &&
    existsb (String.eqb (asciiChar c ++ asciiChar d)) pairMarks = true <-> doubled a c d.
Proof.
  rewrite !andb_true_iff,negb_true_iff,andb_false_iff,Nat.ltb_ge,Nat.eqb_neq,!Nat.ltb_lt,has_mark.
  unfold doubled. fold pairMarks. unfold glyph,asciiChar. intuition lia.
Qed.
Definition shortMark c (xs:input) :=
  if c =? 92 then Some ("DIFF",xs) else
  if (c <? 128) && existsb (String.eqb (asciiChar c)) oneMarks then Some (asciiChar c,xs) else None.
Lemma shortest c xs s tail : shortMark c xs = Some (s,tail) <-> single c s /\ tail = xs.
Proof.
  unfold shortMark,single. fold oneMarks. unfold glyph. fold asciiChar.
  destruct (c =? 92) eqn:C.
  - apply Nat.eqb_eq in C. intuition congruence.
  - apply Nat.eqb_neq in C. destruct (_ && _) eqn:B.
    + rewrite andb_true_iff,Nat.ltb_lt,has_mark in B. split.
      * inversion 1;subst. split;auto. right. repeat split;intuition.
      * intros [[[E _]|[_ [_ [-> _]]]] ->];[contradiction|reflexivity].
    + split;[discriminate|intros [[[]|[_ [P [-> I]]]] _];try contradiction].
      exfalso. apply Bool.diff_false_true. rewrite <- B at 1. now rewrite andb_true_iff,Nat.ltb_lt,has_mark.
Qed.
Lemma symbol_exact a c xs s tail :
  symbol a (c::xs) = Some (s,tail) <-> longest a c xs s tail.
Proof.
  unfold symbol,longest. destruct xs as [|d more];cbv zeta.
  - match goal with |- _ <-> ?Y => change (shortMark c [] = Some (s,tail) <-> Y) end. rewrite shortest. split;[intuition discriminate|intros [[x [H _]]|H];[discriminate|tauto]].
  - destruct (_ && _) eqn:D.
    + apply longest_pair in D. split.
      * inversion 1;subst. left. exists d. auto.
      * intros [[x [E [_ S]]]|[_ [_ N]]];[inversion E;subst;reflexivity|exfalso;eapply N;eauto].
    + assert (N:~ doubled a c d) by (rewrite <- longest_pair;congruence).
      match goal with |- _ <-> ?Y => change (shortMark c (d::more) = Some (s,tail) <-> Y) end. rewrite shortest. split.
      * intros [X T]. right. split;auto. split;auto. intros x r H. now inversion H;subst.
      * intros [[x [E [P _]]]|H];[inversion E;subst;contradiction|tauto].
Qed.

Definition asLexeme a :=
  match a with Identifier s => Name s | Operator s => Mark s
  | Number v => Constant (numberValue v) | Quoted q cs => Constant (quoteValue q cs) end.
Theorem one_exact angles c rest t tail :
  one angles (c::rest) = Some (t,tail) <->
  exists a, t = asLexeme a /\ ordinary angles c rest a tail.
Proof.
  unfold one. split.
  - destruct (wordStart c) eqn:W.
    + destruct (word (c::rest)) as [s r] eqn:E. inversion 1;subst.
      exists (Identifier s). split;[reflexivity|]. split;[now apply start_exact|now apply identifier_exact].
    + assert (A:~alpha c) by (rewrite <- start_exact;congruence).
      destruct (digits c) eqn:D.
      * destruct (numeral _) as [[v r]|] eqn:N;[|discriminate]. inversion 1;subst.
        apply numeral_exact in N as [a [-> HH]]. exists (Number a).
        split;[reflexivity|]. cbn [ordinary]. apply digit_exact in D;auto.
      * assert (B:~decimalDigit c) by (rewrite <- digit_exact;congruence).
        destruct (_ || _) eqn:Q.
        -- destruct (quotedValue _ _) as [[v r]|] eqn:R;[|discriminate]. inversion 1;subst.
           apply literal_body_exact in R as [cs [L ->]]. exists (Quoted c cs).
           split;[reflexivity|]. rewrite orb_true_iff,!Nat.eqb_eq in Q. cbn [ordinary];auto.
        -- destruct (symbol _ _) as [[s r]|] eqn:S;[|discriminate]. inversion 1;subst.
           exists (Operator s). split;[reflexivity|]. cbn [ordinary].
           apply symbol_exact in S. rewrite orb_false_iff,!Nat.eqb_neq in Q. tauto.
  - intros [a [-> H]]. destruct a as [s|s|v|q cs];cbn [ordinary] in H.
    + destruct H as [A E]. apply start_exact in A. apply identifier_exact in E. now rewrite A,E.
    + destruct H as [A [D [Q L]]]. apply symbol_exact in L.
      rewrite <- start_exact in A. rewrite <- digit_exact in D.
      rewrite (not_true_is_false _ A),(not_true_is_false _ D).
      assert (B:(c =? 34) || (c =? 39) = false) by (rewrite orb_false_iff,!Nat.eqb_neq;tauto).
      now rewrite B,L.
    + destruct H as [A [D N]]. rewrite <- start_exact in A. apply digit_exact in D.
      now rewrite (not_true_is_false _ A),D,(number_complete _ _ _ N).
    + destruct H as [A [D [Q [-> B]]]]. rewrite <- start_exact in A. rewrite <- digit_exact in D.
      assert (T:(q =? 34) || (q =? 39) = true) by (now rewrite orb_true_iff,!Nat.eqb_eq).
      rewrite (not_true_is_false _ A),(not_true_is_false _ D),T.
      assert (V:quotedValue q rest = Some (quoteValue q cs,tail)) by
        (apply literal_body_exact;exists cs;auto). now rewrite V.
Qed.
