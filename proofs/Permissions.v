From Coq Require Import List Bool String Ascii Arith ZArith Lia QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language Integration
  Scheduling Scanning Bindings Spans FamilyCheck ModuleCheck Rules.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

(* Counts use Z, including the product of nested loop cardinalities.
   A direct move redirects subsequent references to the same budget. *)
Definition cost := (Z*Z)%type.
Definition zero : cost := (0%Z,0%Z).
Definition plusCost (u v:cost) := ((fst u+fst v)%Z,(snd u+snd v)%Z).
Definition scaleCost (n:Z) (u:cost) := ((n*fst u)%Z,(n*snd u)%Z).
Definition maximum (u v:cost) := (Z.max (fst u) (fst v),Z.max (snd u) (snd v)).
Definition writeCost i j := if Nat.eqb i j then (0%Z,1%Z) else zero.
Definition truth e := match e with Lit _ (Truth b) | @Witness _ (Truth b) _ => Some b | _ => None end.
Fixpoint readsAt i e : Z :=
  match e with
  | Get j | GetView j => if Nat.eqb i j then 1%Z else 0%Z
  | Forget a | Negate a | Invert a | Belongs _ a | Correct _ _ a | MapOne _ a => readsAt i a
  | MapTwo _ a b => (readsAt i a + readsAt i b)%Z
  | Bin op a b => match op,truth a with Both,Some false | Either,Some true => readsAt i a
    | _,_ => (readsAt i a + readsAt i b)%Z end
  | Invoke _ xs => argReads i xs
  | _ => 0%Z end
with argReads i xs :=
  match xs with Nil => 0%Z | Arg a tail => (readsAt i a + argReads i tail)%Z end.
Fixpoint costFrom i b : cost :=
  match b with
  | ExitWith e => (readsAt i e,0%Z)
  | OutputLine _ es k => plusCost (argReads i es,0%Z) (costFrom i k)
  | Discard a k => plusCost (readsAt i a,0%Z) (costFrom i k)
  | MayEnd j e _ k | StoreIn j e k => plusCost (readsAt i e,if Nat.eqb i j then 1%Z else 0%Z) (costFrom i k)
  | EndLife j k => plusCost (writeCost i j) (costFrom i k)
  | ReturnOwner _ => zero
  | PassOwner x _ j k | Relocate x j k => plusCost (writeCost i j) (costFrom (if Nat.eqb i x then j else i) k)
  | Cond g y n =>
    plusCost (readsAt i g,0%Z) (match truth g with Some true => costFrom i y
      | Some false => costFrom i n | None => maximum (costFrom i y) (costFrom i n) end)
  | Iterate _ s _ a k => plusCost (scaleCost (count s) (costFrom i a)) (costFrom i k)
  | Back _ => zero end.
Definition within (c:cost) r :=
  match kind r with
  | ReadLimit => (fst c <=? Z.of_nat (amount r))%Z
  | WriteLimit => (snd c <=? Z.of_nat (amount r))%Z
  | Duration => true end.
Definition activated e :=
  match e with MapOne u _ => match build1 u (Literal Unit) with
    | Decorated rs _ => rs | _ => [] end | _ => [] end.
Fixpoint budgetsOK b :=
  match b with
  | ExitWith _ | Back _ | ReturnOwner _ => true
  | StoreIn i e k => forallb (within (costFrom i k)) (activated e) && budgetsOK k
  | MayEnd _ _ _ k | Discard _ k | OutputLine _ _ k | EndLife _ k | PassOwner _ _ _ k | Relocate _ _ k => budgetsOK k
  | Cond g a b => match truth g with Some true => budgetsOK a | Some false => budgetsOK b
      | None => budgetsOK a && budgetsOK b end
  | Iterate i s rs a k => (Z.eqb (count s) 0 || (forallb (within (costFrom i a)) rs && budgetsOK a)) && budgetsOK k end.
Theorem accepted_credit i e k r :
  budgetsOK (StoreIn i e k) = true -> In r (activated e) ->
  match kind r with
  | ReadLimit => (fst (costFrom i k) <= Z.of_nat (amount r))%Z
  | WriteLimit => (snd (costFrom i k) <= Z.of_nat (amount r))%Z
  | Duration => True end.
Proof.
  cbn [budgetsOK]. rewrite andb_true_iff,forallb_forall. intros [H _] R.
  specialize (H r R). unfold within in H. destruct (kind r);auto;now apply Z.leb_le.
Qed.
