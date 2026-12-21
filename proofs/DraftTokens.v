From Coq Require Import List String Ascii Arith.
Require Import DraftText DraftLexemes DraftQuotes.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Definition glyph c := String (ascii_of_nat c) "".
Definition doubled (angles c d:nat) :=
  c < 128 /\ d < 128 /\ (angles = 0 \/ c <> 62) /\
  In (glyph c ++ glyph d) ["..";"::";"=>";"->";"==";"!=";"<=";">=";"+=";"-=";"||";"&&"].
Definition single c s :=
  (c = 92 /\ s = "DIFF") \/
  (c <> 92 /\ c < 128 /\ s = glyph c /\
    In s ["(";")";"[";"]";"{";"}";";";":";",";"|";"&";".";"@";"=";"!";"+";"-";"*";"/";"%";"<";">";"?"]).
Definition longest angles c xs s tail :=
  (exists d, xs = d::tail /\ doubled angles c d /\ s = glyph c ++ glyph d) \/
  (single c s /\ tail = xs /\ (forall d more, xs = d::more -> ~doubled angles c d)).
Inductive atom :=
| Identifier (s:string) | Operator (s:string)
| Number (v:number) | Quoted (q:nat) (cs:list nat).
Definition ordinary angles c rest a tail :=
  match a with
  | Identifier s => alpha c /\ wordForm (c::rest) s tail
  | Number v => ~ alpha c /\ decimalDigit c /\ numeralForm (c::rest) v tail
  | Quoted q cs => ~ alpha c /\ ~ decimalDigit c /\ (c = 34 \/ c = 39) /\
      c = q /\ literalBody q rest cs tail
  | Operator s => ~ alpha c /\ ~ decimalDigit c /\ ~(c = 34 \/ c = 39) /\
      longest angles c rest s tail
  end.
