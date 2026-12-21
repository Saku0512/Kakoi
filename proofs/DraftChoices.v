(* Untimed integer families and weighted outcomes, independent of any
   representation of a checker environment or entropy source. *)
From Coq Require Import List Arith ZArith Lia.
Import ListNotations.
Inductive policy := Refuse | Clamp | Evolve (destination:nat).
Record band := Band {
  tag : nat; lower : Z; upper : Z; under : policy; over : policy }.
Inductive disposition := Final (v:Z) | Continue (j:nat).
Inductive respond (edge:Z) : policy -> disposition -> Prop :=
| AtBoundary : respond edge Clamp (Final edge)
| Across j : respond edge (Evolve j) (Continue j).
Definition fitsBand r z := (lower r <= z <= upper r)%Z.
Inductive nextBand (rs:list band) (z:Z) (i:nat) : disposition -> Prop :=
| Stay r : In r rs -> tag r = i -> fitsBand r z -> nextBand rs z i (Final z)
| Below r a : In r rs -> tag r = i -> (z < lower r)%Z ->
    respond (lower r) (under r) a -> nextBand rs z i a
| Above r a : In r rs -> tag r = i -> (upper r < z)%Z ->
    respond (upper r) (over r) a -> nextBand rs z i a.
(* A derivation has no fuel parameter. A forward edge preserves the
   original pending value. The final family predicate runs only at rest. *)
Inductive journey rs (accept:Z -> Prop) z : list nat -> nat -> nat -> Z -> Prop :=
| Finish seen i v : ~In i seen -> nextBand rs z i (Final v) ->
    (exists r, In r rs /\ tag r = i /\ fitsBand r v) -> accept v ->
    journey rs accept z seen i i v
| Forward seen i j last v : ~In i seen -> nextBand rs z i (Continue j) ->
    journey rs accept z (i::seen) j last v -> journey rs accept z seen i last v.
Definition starts rs (accept:Z -> Prop) z i :=
  (exists r, In r rs /\ tag r = i /\ fitsBand r z) /\ accept z.
Lemma visits_member rs z i a : nextBand rs z i a -> In i (map tag rs).
Proof. inversion 1;subst;now apply in_map. Qed.
Theorem no_reentry rs P z seen i j v :
  journey rs P z seen i j v -> ~ In j seen.
Proof. induction 1;[assumption|intro H';apply IHjourney;now right]. Qed.

(* Uniform finite words. A successful draw consumes an arbitrary number
   of rejected words followed by one complete-block index. *)
Definition ticket {A} (xs:list A) u a :=
  exists block j, u = block * length xs + j /\ nth_error xs j = Some a.
Definition unused width size u := width - width mod size <= u.
Inductive samples {A} (xs:list A) width : list nat -> A -> list nat -> Prop :=
| Hit u us x : ~unused width (length xs) u -> ticket xs u x ->
    samples xs width (u::us) x us
| Retry u us x tail : unused width (length xs) u -> samples xs width us x tail ->
    samples xs width (u::us) x tail.
Fixpoint weightOf {A} (event:A -> bool) (xs:list (A*nat)) :=
  match xs with [] => 0 | (v,n)::rest =>
    (if event v then n else 0) + weightOf event rest end.
Definition oddsRatio a b c d := b > 0 /\ d > 0 /\ a*d = b*c.
