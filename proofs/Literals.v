(* Decode scalar sequences before interning source tokens. Input bytes are
   mathematical integers, so the recognizer checks both ends of each range. *)
From Coq Require Import List Bool Lia ZArith Floats.SpecFloat.
Require Import Kakoi Domains Frontend.
Import ListNotations.
Open Scope Z_scope.

Definition between lo hi n := (lo <=? n) && (n <=? hi).
Definition cont := between 128 191.
Definition addByte c b := 64*c + (b-128).
Definition unpack (bs : list Z) : option (Z * list Z) :=
  match bs with
  | [] => None
  | b::more =>
    if between 0 127 b then Some (b,more) else
    match more with
    | [] => None
    | c::tail =>
      if negb (cont c) then None else
      if between 194 223 b then Some (addByte (b-192) c,tail) else
      match tail with
      | [] => None
      | d::rest =>
        if negb (cont d) then None else
        if between 224 239 b then
          let n := addByte (addByte (b-224) c) d in
          if 2048 <=? n then Some (n,rest) else None
        else match rest with
        | [] => None
        | e::suffix =>
          if cont e && between 240 244 b then
            let n := addByte (addByte (addByte (b-240) c) d) e in
            if 65536 <=? n then Some (n,suffix) else None
          else None end end end end.
Definition decodeOne bs :=
  match unpack bs with
  | Some (n,rest) =>
    if between 0 1114111 n && negb (between 55296 57343 n)
    then Some (Z.to_nat n,rest) else None
  | _ => None end.
Lemma unpack_shorter bs n rest :
  unpack bs = Some (n,rest) -> (length rest < length bs)%nat.
Proof.
  unfold unpack. intro E.
  repeat match type of E with
  | context [match ?x with _ => _ end] => destruct x eqn:?; try discriminate
  end; inversion E; subst; cbn; lia.
Qed.
Theorem valid_scalar bs c rest :
  decodeOne bs = Some (c,rest) ->
  scalar c /\ (length rest < length bs)%nat.
Proof.
  unfold decodeOne. destruct (unpack bs) as [[n more]|] eqn:E; [|discriminate].
  destruct (_ && _) eqn:V; inversion 1; subst.
  split; [|eapply unpack_shorter; eauto].
  unfold between in V. rewrite andb_true_iff,negb_true_iff,
    andb_true_iff,andb_false_iff,!Z.leb_le,!Z.leb_gt in V.
  unfold scalar. rewrite Z2Nat.id; lia.
Qed.
Fixpoint decode fuel bs :=
  match bs,fuel with
  | [],_ => Some []
  | _::_,O => None
  | _::_,S n => match decodeOne bs with
    | Some (c,rest) => option_map (cons c) (decode n rest)
    | None => None end end.
Inductive decoded : list Z -> list nat -> Prop :=
| Empty : decoded [] []
| More bs c rest cs : decodeOne bs = Some (c,rest) -> decoded rest cs ->
    decoded bs (c::cs).
Lemma decode_sound fuel bs cs :
  decode fuel bs = Some cs -> decoded bs cs.
Proof.
  revert bs cs. induction fuel; intros [|b bs] cs E;
    try (inversion E; subst; constructor; fail); try discriminate.
  change (match decodeOne (b::bs) with
    | Some (c,rest) => option_map (cons c) (decode fuel rest)
    | None => None end = Some cs) in E.
  destruct (decodeOne _) as [[c rest]|] eqn:C; [|discriminate].
  destruct (decode fuel rest) eqn:R; inversion E; subst. econstructor; eauto.
Qed.
Lemma decode_complete bs cs : decoded bs cs ->
  forall n, (length bs <= n)%nat -> decode n bs = Some cs.
Proof.
  induction 1; intros n B; [destruct n; reflexivity|].
  destruct (valid_scalar _ _ _ H) as [_ L].
  destruct n; [lia|]. destruct bs; [discriminate|].
  cbn [decode]. rewrite H, IHdecoded by lia. reflexivity.
Qed.
Theorem string_decoded bs cs :
  decode (length bs) bs = Some cs -> strings (Str cs).
Proof.
  intro E. apply decode_sound in E. exists cs. split; [reflexivity|].
  induction E; [constructor|]. constructor; auto. eapply valid_scalar; eauto.
Qed.
Example japanese_text :
  decode 3 [227;131;143] = Some [Z.to_nat 12495].
Proof. vm_compute. reflexivity. Qed.
Example reject_surrogate : decode 3 [237;160;128] = None.
Proof. vm_compute. reflexivity. Qed.
Example reject_overlong : decode 2 [192;128] = None.
Proof. reflexivity. Qed.

(* Exact scaled integer rounding. No host floating-point operations. *)
Definition nearest n d :=
  let q := n / d in let r := n mod d in
  if 2*r <? d then q
  else if (2*r =? d) && Z.even q then q else Z.succ q.
Theorem nearest_even n d : 0 < d ->
  let q := nearest n d in
  2 * Z.abs (n - d*q) <= d /\
  (2 * Z.abs (n - d*q) = d -> Z.even q = true).
Proof.
  intros D. pose proof (Z.div_mod n d ltac:(lia)) as E.
  pose proof (Z.mod_pos_bound n d D) as B.
  cbv zeta. unfold nearest.
  destruct (2*(n mod d) <? d) eqn:L.
  - apply Z.ltb_lt in L. rewrite Z.abs_eq by lia. lia.
  - apply Z.ltb_ge in L. destruct (_ && _) eqn:T.
    + rewrite andb_true_iff,Z.eqb_eq in T. rewrite Z.abs_eq by lia. split; [lia|tauto].
    + rewrite andb_false_iff,Z.eqb_neq in T. rewrite Z.mul_succ_r,Z.abs_neq by lia.
      split; [lia|]. intro H. rewrite Z.even_succ.
      assert (F : Z.even (n/d) = false) by (destruct T; [lia|auto]).
      rewrite <- Z.negb_odd in F. now apply negb_false_iff in F.
Qed.
Theorem minimum_error n d k : 0 < d ->
  Z.abs (n - d * nearest n d) <= Z.abs (n-d*k).
Proof.
  intro D. destruct (nearest_even n d D) as [B _]. cbn zeta in B.
  destruct (Z.compare_spec k (nearest n d)); [now subst k| |];
    destruct (Z.abs_spec (n-d*nearest n d));
    destruct (Z.abs_spec (n-d*k)); nia.
Qed.

(* Scale in units of the smallest binary64 subnormal. An overflow or an
   invalid encoding cannot enter the scalar literal language. *)
Definition shiftFor n d := Z.max 0 (Z.log2 (n/d) - 52).
Definition pack sign m shift :=
  if m =? 0 then S754_zero sign else
  if m =? 2^53 then S754_finite sign (Z.to_pos (2^52)) (shift-1073)
  else S754_finite sign (Z.to_pos m) (shift-1074).
Definition decimal sign coefficient places :=
  let n := coefficient * 2^1074 in
  let d := 10^places in
  let shift := shiftFor n d in
  let f := pack sign (nearest n (d * 2^shift)) shift in
  if (0 <=? coefficient) && (0 <=? places) && valid_binary 53 1024 f
  then Some f else None.
Theorem decimal_valid sign coefficient places f :
  decimal sign coefficient places = Some f ->
  valid_binary 53 1024 f = true /\
  (f = S754_zero sign \/ exists m e, f = S754_finite sign m e).
Proof.
  unfold decimal. cbv zeta. destruct (_ && _) eqn:E; inversion 1; subst.
  apply andb_true_iff in E. split; [exact (proj2 E)|].
  unfold pack. destruct (_ =? 0); [auto|]. destruct (_ =? _); eauto.
Qed.
Example literal_one : decimal false 10 1 =
  Some (S754_finite false (Z.to_pos (2^52)) (-52)).
Proof. vm_compute. reflexivity. Qed.
Example negative_zero : decimal true 0 2 = Some (S754_zero true).
Proof. vm_compute. reflexivity. Qed.
