From Coq Require Import List String Bool Ascii ZArith Lia Sorting.Sorted Sorting.Permutation.
Require Import Kakoi Domains Schema Formatting DraftText DraftOutput.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope Z_scope.
Definition code (a:ascii) := Z.of_nat (nat_of_ascii a).
Lemma byte_code z : 0 <= z < 256 -> code (charByte z) = z.
Proof. intro L. unfold code,charByte. rewrite nat_ascii_embedding;lia. Qed.
Lemma encode_one x tail : scalarValue (Z.of_nat x) ->
  encodedScalar (map code (encodeRune x) ++ tail) (Z.of_nat x) tail.
Proof.
  unfold encodeRune,continuation. generalize (Z.of_nat x). intros z H.
  unfold scalarValue in H.
  pose proof (Z.div_mod z 64 ltac:(lia)). pose proof (Z.mod_pos_bound z 64 ltac:(lia)).
  pose proof (Z.div_mod z 4096 ltac:(lia)). pose proof (Z.mod_pos_bound z 4096 ltac:(lia)).
  pose proof (Z.div_mod z 262144 ltac:(lia)). pose proof (Z.mod_pos_bound z 262144 ltac:(lia)).
  pose proof (Z.div_mod (z/64) 64 ltac:(lia)). pose proof (Z.mod_pos_bound (z/64) 64 ltac:(lia)).
  pose proof (Z.div_mod (z/4096) 64 ltac:(lia)). pose proof (Z.mod_pos_bound (z/4096) 64 ltac:(lia)).
  repeat rewrite Z.div_div in * by lia. change (64*64) with 4096 in *. change (4096*64) with 262144 in *.
  repeat match goal with
  | |- context [if ?a <? ?b then _ else _] =>
      let E := fresh in destruct (a <? b) eqn:E;
        [apply Z.ltb_lt in E | apply Z.ltb_ge in E]
  end;cbn [map app];repeat rewrite byte_code by lia.
  - constructor;lia.
  - replace z with (64*(192+z/64-192)+(128+z mod 64-128)) at 3 by lia.
    apply Two;unfold trail;lia.
  - replace z with (4096*(224+z/4096-224)+64*(128+z/64 mod 64-128)+(128+z mod 64-128)) at 4 by lia.
    apply Three;unfold trail;lia.
  - replace z with (262144*(240+z/262144-240)+4096*(128+z/4096 mod 64-128)+
      64*(128+z/64 mod 64-128)+(128+z mod 64-128)) at 5 by lia.
    apply Four;unfold trail;lia.
Qed.
Theorem encode_all xs : Forall (fun c => scalarValue (Z.of_nat c)) xs ->
  utf8 (octets (string_of_list_ascii (flat_map encodeRune xs))) xs.
Proof.
  unfold octets. rewrite list_ascii_of_string_of_list_ascii.
  induction 1 as [|c cs C _ I];[constructor|]. cbn [flat_map]. rewrite map_app.
  replace c with (Z.to_nat (Z.of_nat c)) at 2 by lia.
  eapply MoreText;[apply encode_one;exact C|exact C|exact I].
Qed.
Lemma insert_members a xs : Permutation (a::xs) (addField a xs).
Proof.
  induction xs as [|b xs I];cbn [addField];[constructor;constructor|].
  destruct (String.compare _ _);try apply Permutation_refl;
    (eapply Permutation_trans;[apply perm_swap|apply perm_skip;exact I]).
Qed.
Lemma insert_order a xs : Sorted orderFields xs -> Sorted orderFields (addField a xs).
Proof.
  induction 1 as [|b xs S I H];cbn [addField];[repeat constructor|].
  destruct (String.compare (fst a) (fst b)) eqn:E.
  all: try solve [constructor;[constructor;assumption|constructor;unfold orderFields;congruence]].
  all: constructor;[assumption|];destruct xs as [|c xs];cbn [addField];
    try destruct (String.compare (fst a) (fst c));try solve [inversion H;constructor;assumption];
    constructor;unfold orderFields;rewrite String.compare_antisym,E;discriminate.
Qed.

Theorem record_order xs :
  Permutation xs (fold_right addField [] xs) /\ Sorted orderFields (fold_right addField [] xs).
Proof.
  induction xs as [|x xs [P S]];cbn;[split;constructor|].
  split;[eapply Permutation_trans;[apply perm_skip;exact P|apply insert_members]|now apply insert_order].
Qed.
Definition placed (d:desc) v p := printed p (displayValue d v).
Definition alphabet cs := Forall (fun c => scalarValue (Z.of_nat c)) cs.
Lemma text_placed d cs : alphabet cs -> placed d (Str cs) (Characters cs).
Proof. destruct d. intro H. constructor. now apply encode_all. Qed.
Lemma rune_placed d c : scalarValue (Z.of_nat c) -> placed d (Rune c) (Characters [c]).
Proof.
  destruct d. intro H. constructor. pose proof (encode_all [c] ltac:(constructor;auto)) as A.
  cbn [flat_map] in A. now rewrite app_nil_r in A.
Qed.
Theorem array_placed name t opts key child vs ds :
  Forall2 (placed child) vs ds ->
  placed (D name t opts [(key,child)]) (Array vs) (Elements ds).
Proof.
  intro A. unfold placed. cbn [displayValue map snd]. constructor.
  induction A;cbn;constructor;auto.
Qed.
Definition fieldPlaced (children:list (string*desc)) (v:nat * datum) (p:string*doc) :=
  exists child, nth_error children (fst v) = Some (fst p,child) /\ placed child (snd v) (snd p).
Theorem record_placed name t opts children vs ds :
  Forall2 (fieldPlaced children) vs ds ->
  placed (D name t opts children) (RecordData vs) (Named ds).
Proof.
  intro A. unfold placed. cbn [displayValue]. unfold renderFields.
  eapply RecordText;[|apply (proj1 (record_order _))|apply (proj2 (record_order _))].
  induction A as [|[i v] [n p] vs ds H _ I];cbn [map];constructor;auto.
  destruct H as [child [H V]]. cbn [fst snd] in *.
  erewrite nth_error_nth with (x:=(n,displayValue child));[split;[reflexivity|exact V]|]. rewrite nth_error_map,H. reflexivity.
Qed.
Theorem output_placed ds vs ps :
  List.length ds = List.length vs ->
  Forall2 (fun item p => placed (fst item) (snd item) p) (List.combine ds vs) ps ->
  wholeLine ps (renderLine ds vs).
Proof.
  intros L F. unfold renderLine,joinedText,wholeLine. eexists. split;[|reflexivity].
  induction F;cbn;constructor;auto.
Qed.
