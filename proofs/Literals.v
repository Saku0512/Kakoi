(* Decode scalar sequences before interning source tokens. Input bytes are
   mathematical integers, so the recognizer checks both ends of each range. *)
From Coq Require Import List Bool Lia ZArith Floats.SpecFloat.
Require Import Kakoi Domains Frontend.
Require Export Binary64.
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
Theorem decimal_conversion sign c p : 0 <= c -> 0 <= p ->
  let n := c * 2^1074 in let d := 10^p in
  (decimal sign c p = None <-> 2^2098 <= rounded n d) /\
  forall f, decimal sign c p = Some f ->
    floats (Float f) /\ units f = rounded n d /\
    (forall m e, grid m e -> Z.abs (n-d*units f) <= Z.abs (n-d*(2^e*m))) /\
    (2 * Z.abs (n-d*units f) = d*2^shiftFor n d -> Z.even (mant n d) = true).
Proof.
  intros C P n d. assert (N : 0 <= n) by (unfold n;lia).
  assert (D : 0 < d) by (unfold d;apply Z.pow_pos_nonneg;lia).
  pose proof (round_spec sign n d N D) as [I F].
  unfold decimal. rewrite (proj2 (Z.leb_le _ _) C),(proj2 (Z.leb_le _ _) P).
  cbn [andb]. fold n d. unfold round64 in I,F. cbv zeta in *.
  unfold mant in I,F.
  destruct (valid_binary _ _ _) eqn:E.
  - assert (A : infinity (pack sign (nearest n (d * 2 ^ shiftFor n d)) (shiftFor n d)) = false).
    { unfold pack. destruct (_ =? _); [reflexivity|destruct (_ =? _);reflexivity]. }
    rewrite A in I. split.
    + split; [discriminate|intro H; apply I in H;discriminate].
    + intros f H. inversion H;subst. split; [eexists;split;[reflexivity|exact E]|exact (F A)].
  - split; [split;[intros;apply I;reflexivity|auto]|discriminate].
Qed.

Example halfway_subnormal : round64 false 1 2 = S754_zero false.
Proof. vm_compute. reflexivity. Qed.
Example carry_to_normal : round64 false (2^53-1) 2 =
  S754_finite false (Z.to_pos (2^52)) (-1074).
Proof. vm_compute. reflexivity. Qed.
Example overflow_midpoint :
  round64 false (2^2098-2^2044) 1 = S754_infinity false.
Proof. vm_compute. reflexivity. Qed.
Example before_overflow :
  round64 false (2^2098-2^2044-1) 1 = S754_finite false (Z.to_pos (2^53-1)) 971.
Proof. vm_compute. reflexivity. Qed.
Example negative_divisor :
  div64 (S754_finite false 1 (-1074)) (S754_zero true) = S754_infinity true.
Proof. reflexivity. Qed.
Example exact_cancellation :
  add64 (S754_finite true 1 (-1074)) (S754_finite false 1 (-1074)) = S754_zero false.
Proof. vm_compute. reflexivity. Qed.
Example both_negative : add64 (S754_zero true) (S754_zero true) = S754_zero true.
Proof. vm_compute. reflexivity. Qed.
