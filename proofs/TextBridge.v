From Coq Require Import List Bool ZArith Lia String Ascii.
Require Import DraftText Literals Lexing Escapes Scanning.
Import ListNotations.
Open Scope list_scope.
Open Scope Z_scope.
Lemma between_iff lo hi z : between lo hi z = true <-> lo <= z <= hi.
Proof. unfold between. now rewrite andb_true_iff,!Z.leb_le. Qed.
Lemma scalar_iff z :
  between 0 1114111 z && negb (between 55296 57343 z) = true <-> scalarValue z.
Proof.
  unfold scalarValue,between. rewrite andb_true_iff,negb_true_iff,
    andb_true_iff,andb_false_iff,!Z.leb_le,!Z.leb_gt. lia.
Qed.
Lemma unpack_form bs z tail : unpack bs = Some (z,tail) -> encodedScalar bs z tail.
Proof.
  unfold unpack. destruct bs as [|b bs];[discriminate|].
  destruct (between 0 127 b) eqn:A.
  - inversion 1;subst. constructor. apply between_iff in A;lia.
  - destruct bs as [|c bs];[discriminate|]. destruct (cont c) eqn:C;[|discriminate].
    apply between_iff in C. cbn [negb]. destruct (between 194 223 b) eqn:B.
    + inversion 1;subst. apply Two;unfold trail,addByte in *;apply between_iff in B;lia.
    + destruct bs as [|d bs];[discriminate|]. destruct (cont d) eqn:D;[|discriminate].
      apply between_iff in D. cbn [negb]. destruct (between 224 239 b) eqn:E.
      * destruct (_ <=? _) eqn:L;[|discriminate]. inversion 1;subst.
        apply Z.leb_le in L. apply between_iff in E. unfold addByte in *.
        replace (64*(64*(b-224)+(c-128))+(d-128)) with
          (4096*(b-224)+64*(c-128)+(d-128)) by ring.
        apply Three;unfold trail;lia.
      * destruct bs as [|e bs];[discriminate|].
        destruct (_ && _) eqn:F;[|discriminate]. destruct (_ <=? _) eqn:L;[|discriminate].
        inversion 1;subst. apply Z.leb_le in L. unfold cont in F.
        rewrite andb_true_iff,!between_iff in F. unfold addByte in *.
        replace (64*(64*(64*(b-240)+(c-128))+(d-128))+(e-128)) with
          (262144*(b-240)+4096*(c-128)+64*(d-128)+(e-128)) by ring.
        apply Four;unfold trail;lia.
Qed.
Lemma unpack_complete bs z tail :
  encodedScalar bs z tail -> scalarValue z -> unpack bs = Some (z,tail).
Proof.
  intros H S. destruct H;unfold unpack,cont;unfold scalarValue,trail in *.
  all: repeat match goal with
  | |- context[between ?l ?h ?x] =>
     destruct (between l h x) eqn:?;
     match goal with
     | H:between l h x=true |- _ => apply between_iff in H
     | H:between l h x=false |- _ => unfold between in H;rewrite andb_false_iff,!Z.leb_gt in H end;
     try lia
  | |- context[cont ?c] => rewrite (proj2 (between_iff 128 191 c) ltac:(lia))
  | |- context[?x <=? ?y] => rewrite (proj2 (Z.leb_le x y) ltac:(unfold addByte;lia))
  end;cbn [negb andb];unfold addByte;try solve [f_equal;f_equal;ring].
Qed.
Theorem utf8_exact bs cs : decoded bs cs <-> utf8 bs cs.
Proof.
  split.
  - induction 1;[constructor|]. unfold decodeOne in H.
    destruct (unpack bs) as [[z tail]|] eqn:U;[|discriminate].
    destruct (_ && _) eqn:B;inversion H;subst.
    econstructor;[apply unpack_form,U|apply scalar_iff,B|assumption].
  - induction 1;[constructor|]. econstructor;[|exact IHutf8].
    unfold decodeOne. rewrite (unpack_complete _ _ _ H H0),(proj2 (scalar_iff _) H0). reflexivity.
Qed.
Theorem file_encoding s cs : scalars s = Some cs <-> utf8 (bytes s) cs.
Proof.
  rewrite <- utf8_exact. split;[apply decode_sound|].
  intro H. apply decode_complete;[exact H|]. unfold bytes. rewrite length_map. clear H. induction s;cbn;lia.
Qed.
Open Scope nat_scope.
Lemma line_exact xs tail : commentLine xs = tail <-> endLine xs tail.
Proof.
  split.
  - intros <-. induction xs;[constructor|]. cbn [commentLine].
    destruct (a =? 10) eqn:E;[apply Nat.eqb_eq in E;subst;constructor|].
    constructor;[apply Nat.eqb_neq,E|assumption].
  - induction 1;try reflexivity. cbn [commentLine]. now rewrite (proj2 (Nat.eqb_neq _ _) H).
Qed.
Lemma block_exact xs tail : commentBlock xs = Some tail <-> endBlock xs tail.
Proof.
  split.
  - induction xs as [|x xs IH];[discriminate|]. destruct xs as [|y ys];[discriminate|].
    change ((if (x =? 42) && (y =? 47) then Some ys else commentBlock (y::ys)) = Some tail -> endBlock (x::y::ys) tail).
    destruct (_ && _) eqn:E.
    + rewrite andb_true_iff,!Nat.eqb_eq in E. destruct E as [-> ->]. inversion 1;constructor.
    + intro H. constructor;[now rewrite andb_false_iff,!Nat.eqb_neq in E|auto].
  - induction 1;[reflexivity|].
    change ((if (c =? 42) && (d =? 47) then Some more else commentBlock (d::more)) = Some tail).
    destruct (_ && _) eqn:E;auto. rewrite andb_true_iff,!Nat.eqb_eq in E. tauto.
Qed.
Lemma digit_exact c : digits c = true <-> decimalDigit c.
Proof. unfold digits,decimalDigit. now rewrite andb_true_iff,!Nat.leb_le. Qed.
Lemma start_exact c : wordStart c = true <-> alpha c.
Proof.
  unfold wordStart,alpha. rewrite !orb_true_iff,!andb_true_iff,!Nat.leb_le,Nat.eqb_eq. tauto.
Qed.
Lemma part_exact c : wordStart c || digits c = true <-> wordPart c.
Proof. rewrite orb_true_iff,start_exact,digit_exact. reflexivity. Qed.
Lemma word_complete cs rest : Forall wordPart cs -> stops wordPart rest ->
  word (cs++rest) = (letters cs,rest).
Proof.
  intros H R. induction H.
  - destruct rest as [|x xs];[reflexivity|]. cbn [word app].
    destruct (_ || _) eqn:E;[apply part_exact in E;contradiction|reflexivity].
  - cbn [app word]. now rewrite (proj2 (part_exact x) H),IHForall.
Qed.
Theorem identifier_exact xs s rest : word xs = (s,rest) <-> wordForm xs s rest.
Proof.
  split.
  - revert s rest. induction xs as [|x xs IH];intros s rest E;cbn [word] in E.
    + inversion E;subst. exists []. repeat split;constructor.
    + destruct (_ || _) eqn:F.
      * destruct (word xs) as [w tail]. inversion E;subst.
        destruct (IH _ _ eq_refl) as [cs [[J [P Q]] L]]. subst.
        exists (x::cs). split;[split;auto;split;[constructor;[apply part_exact,F|exact P]|auto]|reflexivity].
      * inversion E;subst. exists []. split;[|reflexivity].
        split;[reflexivity|split;[constructor|]]. intro G. apply part_exact in G. congruence.
  - intros [cs [[-> [A B]] <-]]. now apply word_complete.
Qed.

Lemma accumulate_complete cs rest z n : Forall decimalDigit cs -> stops decimalDigit rest ->
  accumulate z n (cs++rest) = (positional z cs,n+List.length cs,rest).
Proof.
  intros F B. revert z n. induction F;intros z n;cbn [app positional List.length].
  - rewrite Nat.add_0_r. destruct rest as [|a r];[reflexivity|]. cbn [accumulate].
    destruct (digits a) eqn:E;[apply digit_exact in E;contradiction|auto].
  - cbn [accumulate]. rewrite (proj2 (digit_exact x) H),IHF,Nat.add_succ_r. reflexivity.
Qed.
Theorem accumulation_exact xs z n c k tail :
  accumulate z n xs = (c,k,tail) <-> numberPart z n xs c k tail.
Proof.
  split.
  - revert z n. induction xs as [|x xs IH];intros z n E;cbn [accumulate] in E.
    + inversion E;subst. exists []. cbn [maximal stops List.length positional]. repeat split;auto;constructor.
    + destruct (digits x) eqn:D.
      * destruct (IH _ _ E) as [part [[X [F B]] [C K]]].
        exists (x::part). split.
        -- split;[now rewrite X|split;[constructor;[apply digit_exact,D|assumption]|assumption]].
        -- split;[exact C|cbn;lia].
      * inversion E;subst. exists []. split.
        -- split;[reflexivity|split;[constructor|]]. intro A. apply digit_exact in A. congruence.
        -- cbn. auto.
  - intros [ds [[-> [F B]] [-> ->]]]. now apply accumulate_complete.
Qed.
Theorem first_block_terminator prefix tail :
  (forall a b, prefix ++ [42;47] = a ++ [42;47] ++ b -> b = []) ->
  commentBlock (prefix ++ [42;47] ++ tail) = Some tail.
Proof.
  induction prefix as [|x xs IH];intro L;[reflexivity|].
  assert (R:forall a b, xs++[42;47] = a++[42;47]++b -> b=[]).
  { intros a b H. apply (L (x::a) b). cbn. now rewrite H. }
  specialize (IH R). rewrite block_exact in *. destruct xs as [|y ys].
  - constructor;[right;discriminate|exact IH].
  - constructor;[|exact IH]. destruct (Nat.eq_dec x 42);[right|auto].
    intro E. subst. specialize (L [] (ys++[42;47]) eq_refl).
    apply app_eq_nil in L. intuition discriminate.
Qed.
