From Coq Require Import List ZArith.
Require Import DraftText.
Import ListNotations.
Open Scope nat_scope.
Definition hexadecimal c v :=
  (48 <= c <= 57 /\ v = c-48) \/ (65 <= c <= 70 /\ v = c-55) \/
  (97 <= c <= 102 /\ v = c-87).
Inductive codepoint : nat -> nat -> list nat -> nat -> list nat -> Prop :=
| EndPoint n v rest : 1 <= n <= 6 -> scalarValue (Z.of_nat v) ->
    codepoint n v (125::rest) v rest
| HexPoint n a c d cs v rest :
    n < 6 -> hexadecimal c d -> codepoint (S n) (16*a+d) cs v rest ->
    codepoint n a (c::cs) v rest.
Definition shortCode c v :=
  (c=110 /\ v=10) \/ (c=114 /\ v=13) \/ (c=116 /\ v=9) \/
  ((c=34 \/ c=39 \/ c=92) /\ v=c).
Inductive unescape : list nat -> nat -> list nat -> Prop :=
| Simple c v tail : shortCode c v -> unescape (c::tail) v tail
| Point xs v tail : codepoint 0 0 xs v tail -> unescape (117::123::xs) v tail.
Inductive quotedText (stop:nat) : list nat -> list nat -> list nat -> Prop :=
| EndQuote tail : quotedText stop (stop::tail) [] tail
| Plain c xs cs tail : c <> stop -> c <> 92 -> c <> 10 -> c <> 13 ->
    quotedText stop xs cs tail -> quotedText stop (c::xs) (c::cs) tail
| Escaped xs rest c cs tail : 92 <> stop -> unescape xs c rest -> quotedText stop rest cs tail ->
    quotedText stop (92::xs) (c::cs) tail.
Definition literalBody q xs cs tail :=
  quotedText q xs cs tail /\ Forall (fun c => scalarValue (Z.of_nat c)) cs /\
  (q = 34 \/ List.length cs = 1).
