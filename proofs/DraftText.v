(* Source text as byte and scalar sequences. These rules contain no
   scanner functions or finite search budget. *)
From Coq Require Import List ZArith String Ascii.
Import ListNotations.
Open Scope list_scope.
Open Scope Z_scope.
Definition scalarValue c := 0 <= c <= 1114111 /\ (c < 55296 \/ 57343 < c).
Definition trail b := 128 <= b <= 191.
Inductive encodedScalar : list Z -> Z -> list Z -> Prop :=
| Ascii b tail : 0 <= b < 128 -> encodedScalar (b::tail) b tail
| Two b c tail : 192 <= b < 224 -> trail c -> 128 <= 64*(b-192)+(c-128) ->
    encodedScalar (b::c::tail) (64*(b-192)+(c-128)) tail
| Three b c d tail : 224 <= b < 240 -> trail c -> trail d ->
    2048 <= 4096*(b-224)+64*(c-128)+(d-128) ->
    encodedScalar (b::c::d::tail) (4096*(b-224)+64*(c-128)+(d-128)) tail
| Four b c d e tail : 240 <= b < 248 -> trail c -> trail d -> trail e ->
    65536 <= 262144*(b-240)+4096*(c-128)+64*(d-128)+(e-128) ->
    encodedScalar (b::c::d::e::tail) (262144*(b-240)+4096*(c-128)+64*(d-128)+(e-128)) tail.
Inductive utf8 : list Z -> list nat -> Prop :=
| EmptyFile : utf8 [] []
| MoreText bs z rest cs : encodedScalar bs z rest -> scalarValue z -> utf8 rest cs ->
    utf8 bs (Z.to_nat z::cs).

Open Scope nat_scope.
Inductive endLine : list nat -> list nat -> Prop :=
| Eof : endLine [] []
| Newline rest : endLine (10::rest) rest
| NotLF c rest tail : c <> 10 -> endLine rest tail -> endLine (c::rest) tail.
Inductive endBlock : list nat -> list nat -> Prop :=
| Close rest : endBlock (42::47::rest) rest
| ContinueBlock c d more tail : (c <> 42 \/ d <> 47) -> endBlock (d::more) tail ->
    endBlock (c::d::more) tail.
Definition alpha c := 65 <= c <= 90 \/ 97 <= c <= 122 \/ c = 95.
Definition decimalDigit c := 48 <= c <= 57.
Definition wordPart c := alpha c \/ decimalDigit c.
Definition stops (p:nat -> Prop) xs :=
  match xs with [] => True | c::_ => ~p c end.
Definition maximal p xs taken rest :=
  xs = taken ++ rest /\ Forall p taken /\ stops p rest.
Definition letters cs := string_of_list_ascii (map ascii_of_nat cs).
Definition wordForm xs s rest := exists part, maximal wordPart xs part rest /\ letters part = s.
Fixpoint positional (base:Z) (xs:list nat) : Z :=
  match xs with [] => base | c::tail => positional (10*base+Z.of_nat (c-48))%Z tail end.
Definition numberPart start places xs coefficient count rest :=
  exists digits, maximal decimalDigit xs digits rest /\
    coefficient = positional start digits /\ count = places + List.length digits.
