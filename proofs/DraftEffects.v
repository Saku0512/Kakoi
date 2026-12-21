(* Permission semantics in terms of paths, sets of identities and
   pointwise changes to balances. No ordering of the ledger is assumed. *)
From Coq Require Import List Arith.
Import ListNotations.
Record limit := Limit {
  coordinate : list nat;
  readIds : list nat; writeIds : list nat;
  expires : option nat; unpaid : list nat }.
Definition intersects (p q:list nat) :=
  (exists suffix, p = q ++ suffix) \/ (exists suffix, q = p ++ suffix).
Definition liveAt now ls := forall r, In r ls ->
  forall endTime, expires r = Some endTime -> now < endTime.
Definition constrained ls := exists r, In r ls /\
  (readIds r <> [] \/ writeIds r <> [] \/ expires r <> None).
Definition readSet ls path i :=
  exists r, In r ls /\ intersects path (coordinate r) /\ In i (unpaid r).
Definition writeSet ls i := exists r, In r ls /\ In i (writeIds r).
Definition canPay (requested:nat -> Prop) (balance:nat -> nat) :=
  forall i, requested i -> 0 < balance i.
Definition spent (requested:nat -> Prop) (old next:nat -> nat) :=
  forall i, (requested i -> old i = S (next i)) /\ (~requested i -> old i = next i).
Inductive decision := Allowed | Expired | Exhausted | Unavailable.
Inductive accessResult (live:Prop) (req:nat -> Prop) (b:nat -> nat) : decision -> Prop :=
| TooLate : ~live -> accessResult live req b Expired
| Overdrawn : live -> ~canPay req b -> accessResult live req b Exhausted
| Succeeds : live -> canPay req b -> accessResult live req b Allowed.
Definition reading time ls path := accessResult (liveAt time ls) (readSet ls path).
Definition overwriting time old new :=
  accessResult (liveAt time new /\ liveAt time old) (writeSet old).
Inductive transferResult now ls : decision -> bool -> Prop :=
| MoveExpired : ~liveAt now ls -> transferResult now ls Expired false
| TakeOwner : liveAt now ls -> constrained ls -> transferResult now ls Allowed true
| KeepOwner : liveAt now ls -> ~constrained ls -> transferResult now ls Allowed false.
Definition surviving old new r :=
  In r new \/ (In r old /\ exists t, In t new /\ coordinate t = coordinate r).
Definition retainedRead old new p i :=
  exists r, surviving old new r /\ intersects p (coordinate r) /\ In i (readIds r).
(* Rejection has no payload. Two requests exposing the same public
   permission facts must have indistinguishable failure outcomes. *)
Theorem access_unique l r b x y :
  accessResult l r b x -> accessResult l r b y -> x = y.
Proof. intros A B. inversion A;inversion B;tauto. Qed.
Theorem debit_unique r b c d :
  spent r b c -> spent r b d ->
  (forall i, r i \/ ~r i) -> forall i, c i = d i.
Proof.
  intros A B D i. specialize (A i). specialize (B i). destruct (D i);intuition congruence.
Qed.
