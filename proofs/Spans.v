(* Closed integer intervals, in ascending order. Cardinalities, lookup and
   ticket selection use binary integers. Only enumeration allocates a list. *)
From Coq Require Import List ZArith Bool Lia.
Import ListNotations.
Open Scope Z_scope.
Definition spans := list (Z*Z).
Definition interval a b : spans := if a <=? b then [(a,b)] else [].
Definition inclZ z (s : spans) :=
  existsb (fun p => (fst p <=? z) && (z <=? snd p)) s.
Definition width p := Z.max 0 (snd p - fst p + 1).
Fixpoint sizeZ (s : spans) :=
  match s with [] => 0 | p::tail => width p + sizeZ tail end.
Fixpoint selectZ (s : spans) i :=
  match s with [] => 0 | p::tail =>
    if i <? width p then fst p + i else selectZ tail (i-width p) end.
Definition expandZ (s : spans) :=
  flat_map (fun p => map (fun i => fst p + Z.of_nat i) (seq 0 (Z.to_nat (width p)))) s.
Lemma width_ok p : 0 <= width p.
Proof. unfold width;lia. Qed.
Lemma size_ok s : 0 <= sizeZ s.
Proof. induction s;cbn;[lia|pose proof (width_ok a);lia]. Qed.
Theorem cardinality_exact s : Z.of_nat (length (expandZ s)) = sizeZ s.
Proof.
  induction s as [|p tail IH];[reflexivity|].
  cbn [sizeZ expandZ flat_map]. rewrite length_app,length_map,length_seq,Nat2Z.inj_add.
  rewrite Z2Nat.id by apply width_ok. unfold expandZ in IH; now rewrite IH.
Qed.
Theorem enumeration_exact s z : In z (expandZ s) <-> inclZ z s = true.
Proof.
  induction s as [|[a b] tail IH];[cbn;intuition discriminate|].
  cbn [expandZ flat_map inclZ existsb fst snd].
  unfold expandZ,inclZ in IH. rewrite in_app_iff,orb_true_iff,IH,andb_true_iff,!Z.leb_le,in_map_iff.
  apply or_iff_compat_r. unfold width. cbn [fst snd].
  split.
  - intros [n [<- H]]. apply in_seq in H. lia.
  - intros H. exists (Z.to_nat (z-a)). split;[lia|apply in_seq;lia].
Qed.
Theorem select_ok s i : 0 <= i < sizeZ s -> inclZ (selectZ s i) s = true.
Proof.
  revert i. induction s as [|[a b] tail IH];intros i H;cbn [sizeZ] in H;[lia|].
  cbn [selectZ inclZ existsb fst snd]. destruct (i <? width (a,b)) eqn:E.
  - apply Z.ltb_lt in E. apply orb_true_iff. left.
    rewrite andb_true_iff,!Z.leb_le. unfold width in *. cbn [fst snd] in *. lia.
  - apply Z.ltb_ge in E. apply orb_true_iff. right. apply IH. lia.
Qed.
Definition sampleZ s n := selectZ s (Z.of_nat n mod sizeZ s).
Lemma sample_ok s : 0 < sizeZ s -> forall n, inclZ (sampleZ s n) s = true.
Proof. intros H n. apply select_ok,Z.mod_pos_bound,H. Qed.
Fixpoint insertZ (a b : Z) (s : spans) : spans :=
  match s with
  | [] => interval a b
  | (c,d)::rest =>
    if b+1 <? c then (a,b)::s else
    if d+1 <? a then (c,d)::insertZ a b rest else
    insertZ (Z.min a c) (Z.max b d) rest end.
Definition unionZ (x y : spans) := fold_right (fun p => insertZ (fst p) (snd p)) y x.
Definition interZ (x y : spans) := flat_map (fun p =>
  flat_map (fun q => interval (Z.max (fst p) (fst q)) (Z.min (snd p) (snd q))) y) x.
Definition subtractZ (p : Z*Z) (x : spans) := flat_map (fun q =>
  interval (fst q) (Z.min (snd q) (fst p-1)) ++
  interval (Z.max (fst q) (snd p+1)) (snd q)) x.
Definition diffZ (x y : spans) := fold_right subtractZ x y.
Definition points (xs : list Z) : spans := fold_right (fun z => insertZ z z) [] xs.
Definition strideZ a b k :=
  if k =? 1 then interval a b else
  map (fun i => let z := a + Z.of_nat i*k in (z,z))
    (seq 0 (Z.to_nat ((b-a)/k+1))).
