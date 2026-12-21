From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Frontend Escapes DraftText DraftQuotes PatternBridge.
Import ListNotations.
Open Scope nat_scope.
Lemma hex_exact c d : hex c = Some d <-> hexadecimal c d.
Proof.
  unfold hex,digits,hexadecimal.
  repeat match goal with
  | |- context [if ?a && ?b then _ else _] =>
      let H := fresh in destruct (a && b) eqn:H;
      [rewrite andb_true_iff,!Nat.leb_le in H|rewrite andb_false_iff,!Nat.leb_gt in H]
  end;split;intros Hx;try discriminate;try (injection Hx;intros);try (f_equal);lia.
Qed.
Lemma unicode_exact xs n a v tail : n <= 6 ->
  (unicode n a xs = Some (v,tail) <-> codepoint n a xs v tail).
Proof.
  intro N. split.
  - revert n a N. induction xs as [|c xs I];intros n a N;cbn [unicode];[discriminate|].
    destruct (c =? 125) eqn:C.
    + apply Nat.eqb_eq in C;subst. destruct (_ && _) eqn:B;[|discriminate].
      rewrite andb_true_iff,Nat.ltb_lt,valid_scalar in B.
      inversion 1;subst;constructor;intuition lia.
    + destruct (n <? 6) eqn:B;[|discriminate]. apply Nat.ltb_lt in B.
      destruct (hex c) as [d|] eqn:D;[|discriminate].
      intro H. eapply HexPoint;[exact B|exact (proj1 (hex_exact c d) D)|]. apply I;[lia|exact H].
  - intro P. clear N. induction P as [n v rest B S|n a c d cs v rest B H P I].
    + cbn [unicode]. rewrite (proj2 (valid_scalar v) S),(proj2 (Nat.ltb_lt 0 n) ltac:(lia)). reflexivity.
    + cbn [unicode]. rewrite (proj2 (Nat.eqb_neq c 125) ltac:(unfold hexadecimal in H;lia)),
        (proj2 (Nat.ltb_lt n 6) B),(proj2 (hex_exact c d) H). exact I.
Qed.
Lemma escape_exact xs v tail : escaped false xs = Some (v,tail) <-> unescape xs v tail.
Proof.
  split.
  - destruct xs as [|c xs];[discriminate|]. unfold escaped.
    destruct (c =? 117) eqn:C.
    + apply Nat.eqb_eq in C;subst. destruct xs as [|h xs];[discriminate|].
      destruct (h =? 123) eqn:H;[|discriminate]. apply Nat.eqb_eq in H;subst.
      intro E. constructor. apply unicode_exact;auto with arith.
    + repeat match goal with |- context [if ?a =? ?b then _ else _] =>
        let X:=fresh in destruct (a =? b) eqn:X;[apply Nat.eqb_eq in X|apply Nat.eqb_neq in X] end;
        try (inversion 1;subst;apply Simple;unfold shortCode;lia).
      destruct (existsb _ _) eqn:B;[|discriminate]. apply existsb_exists in B as [x [I E]].
      apply Nat.eqb_eq in E. cbn [In] in I. inversion 1;subst. apply Simple. unfold shortCode;lia.
  - intro U. destruct U as [c v tail H|xs v tail P].
    + destruct H as [[-> ->]|[[-> ->]|[[-> ->]|[[-> | [-> | ->]] ->]]]];reflexivity.
    + change (unicode 0 0 xs = Some (v,tail)). apply unicode_exact;auto with arith.
Qed.
Lemma escape_shortens xs c rest : unescape xs c rest -> length rest < length xs.
Proof.
  destruct 1 as [|xs c rest P];[cbn;lia|].
  assert (B:forall n a s v t, codepoint n a s v t -> length t < length s).
  { intros n a s v t D. induction D;cbn;lia. }
  specialize (B _ _ _ _ _ P). cbn. lia.
Qed.
Lemma quoted_sound fuel q xs cs tail :
  quoted fuel q xs = Some (cs,tail) -> quotedText q xs cs tail.
Proof.
  revert xs cs. induction fuel as [|k I];intros xs cs;destruct xs as [|c xs];try discriminate.
  cbn [quoted]. destruct (c =? q) eqn:E.
  - apply Nat.eqb_eq in E. inversion 1;subst;constructor.
  - apply Nat.eqb_neq in E. destruct (c =? 92) eqn:B.
    + apply Nat.eqb_eq in B;subst. destruct (escaped _ _) as [[v t]|] eqn:V;[|discriminate].
      destruct (quoted k q t) as [[ys zs]|] eqn:R;[|discriminate].
      inversion 1;subst. eapply Escaped;[exact E|apply escape_exact;exact V|auto].
    + apply Nat.eqb_neq in B. destruct (oneline c) eqn:L;[|discriminate].
      unfold oneline in L. rewrite negb_true_iff,orb_false_iff,!Nat.eqb_neq in L.
      destruct (quoted k q xs) as [[ys zs]|] eqn:R;[|discriminate].
      inversion 1;subst. apply Plain;intuition.
Qed.
Lemma quoted_complete q xs cs tail :
  quotedText q xs cs tail -> forall fuel, length xs <= fuel ->
    quoted fuel q xs = Some (cs,tail).
Proof.
  induction 1 as [t|c xs cs t C B N R T I|xs r c cs t C U T I];
    intros [|k] L;cbn [length] in L;try lia;cbn [quoted].
  - now rewrite Nat.eqb_refl.
  - rewrite (proj2 (Nat.eqb_neq _ _) C),(proj2 (Nat.eqb_neq _ _) B).
    unfold oneline. rewrite (proj2 (Nat.eqb_neq _ _) N),(proj2 (Nat.eqb_neq _ _) R).
    cbn [negb orb]. now rewrite I by lia.
  - rewrite (proj2 (Nat.eqb_neq _ _) C),Nat.eqb_refl,(proj2 (escape_exact _ _ _) U).
    pose proof (escape_shortens _ _ _ U). now rewrite I by lia.
Qed.
Theorem quoted_exact q xs cs tail :
  quoted (length xs) q xs = Some (cs,tail) <-> quotedText q xs cs tail.
Proof. split;[apply quoted_sound|intro H;now apply quoted_complete]. Qed.

Definition quoteValue q cs :=
  if q =? 34 then Str cs else Rune (hd 0 cs).
Lemma valid_characters cs :
  forallb scalarb cs = true <-> Forall (fun c => scalarValue (Z.of_nat c)) cs.
Proof. rewrite forallb_forall,Forall_forall. setoid_rewrite valid_scalar. reflexivity. Qed.
Theorem literal_body_exact q xs v tail :
  quotedValue q xs = Some (v,tail) <->
  exists cs, literalBody q xs cs tail /\ v = quoteValue q cs.
Proof.
  unfold quotedValue,literalBody. split.
  - destruct (quoted _ _ _) as [[cs rest]|] eqn:T;[|discriminate].
    destruct (forallb _ _) eqn:V;[|discriminate]. apply valid_characters in V.
    apply quoted_exact in T. unfold quoteValue.
    destruct (q =? 34) eqn:Q.
    + apply Nat.eqb_eq in Q. inversion 1;subst. exists cs. auto.
    + destruct cs as [|x [|y ys]];try discriminate. inversion 1;subst. exists [x]. auto.
  - intros [cs [[T [V A]] ->]]. unfold quoteValue.
    rewrite (proj2 (quoted_exact _ _ _ _) T),(proj2 (valid_characters _) V).
    destruct (q =? 34) eqn:Q;[reflexivity|]. apply Nat.eqb_neq in Q.
    destruct cs as [|x [|y ys]];cbn [length] in A;try lia;reflexivity.
Qed.
