(* Maximal integer and fractional parts. A dot starts a fraction only
   when the very next scalar is a decimal digit. *)
From Coq Require Import List ZArith Floats.SpecFloat.
Require Import DraftText DraftNumbers.
Import ListNotations.
Definition hasFraction xs :=
  exists d tail, xs = 46%nat::d::tail /\ decimalDigit d.
Inductive number := Integer (z:Z) | Binary (x:spec_float).
Inductive numeralForm (xs:list nat) : number -> list nat -> Prop :=
| Whole z n rest : numberPart 0 0 xs z n rest -> ~hasFraction rest ->
    numeralForm xs (Integer z) rest
| Decimal z n rest digits m k tail f :
    numberPart 0 0 xs z n rest -> hasFraction rest -> rest = 46%nat::digits ->
    numberPart z 0 digits m k tail -> (0 <= m)%Z ->
    rounds false (m * 2^1074)%Z (10 ^ Z.of_nat k)%Z f ->
    (match f with S754_finite _ _ _ | S754_zero _ => True | _ => False end) ->
    numeralForm xs (Binary f) tail.
