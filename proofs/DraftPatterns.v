(* Regular expressions on decoded scalar sequences. Repetition counts
   pieces, even when an individual piece is the empty word. *)
From Coq Require Import List Arith ZArith.
Require Import DraftText.
Import ListNotations.
Open Scope nat_scope.
Definition validRange (p:nat*nat) :=
  scalarValue (Z.of_nat (fst p)) /\ scalarValue (Z.of_nat (snd p)) /\ fst p <= snd p.
Definition inClass (rs:list (nat*nat)) x :=
  exists l h, In (l,h) rs /\ l <= x <= h.
Inductive form :=
| Letter (x:nat) | Wild | Ranges (negative:bool) (rs:list (nat*nat))
| Either (a b:form) | Together (a b:form)
| Copies (lo:nat) (hi:option nat) (a:form).
Definition language := list nat -> Prop.
Definition pieces (P:language) n w :=
  exists ws, length ws = n /\ Forall P ws /\ w = List.concat ws.
Fixpoint accepts (r:form) (w:list nat) : Prop :=
  match r with
  | Letter x => w = [x]
  | Wild => exists x, w = [x]
  | Ranges neg rs => exists x, w = [x] /\ (if neg then ~inClass rs x else inClass rs x)
  | Either a b => accepts a w \/ accepts b w
  | Together a b => exists u v, w = u ++ v /\ accepts a u /\ accepts b v
  | Copies lo hi a => exists n, lo <= n /\
       (match hi with Some h => n <= h | None => True end) /\ pieces (accepts a) n w
  end.
Fixpoint legal (r:form) : Prop :=
  match r with
  | Letter x => scalarValue (Z.of_nat x)
  | Wild => True
  | Ranges _ rs => rs <> [] /\ Forall validRange rs
  | Either a b | Together a b => legal a /\ legal b
  | Copies l h a => legal a /\ match h with Some n => l <= n | None => True end
  end.
