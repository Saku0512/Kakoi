(* The helper evaluator traverses ranks by binary decomposition. Specify it
   with a linear list and the position of the first return or failure. *)
From Coq Require Import List ZArith Lia.
Require Import Kakoi Domains ModuleCheck RankLaws Models Inline.
Import ListNotations.
Open Scope Z_scope.
Fixpoint firstResult (xs:list outcome) : outcome :=
  match xs with
  | [] => Some None
  | Some None::tail => firstResult tail
  | v::_ => v end.
Lemma firstResult_app xs ys : firstResult (xs++ys) =
  match firstResult xs with Some None => firstResult ys | r => r end.
Proof. induction xs as [|[[v|]|] xs IH];cbn;auto. Qed.
Lemma first_one x : firstResult [x] = x.
Proof. destruct x as [[v|]|];reflexivity. Qed.
Theorem helper_order n item i :
  visitRanks n item i = firstResult (map item (ranks i (Pos.to_nat n))).
Proof.
  revert i. induction n;intro i;cbn [visitRanks].
  - replace (Pos.to_nat (xI n)) with (Pos.to_nat n + (Pos.to_nat n + 1))%nat by lia.
    rewrite ranks_add,ranks_add,singleton_rank,!map_app,!firstResult_app.
    replace (Z.of_nat (Pos.to_nat n)) with (Zpos n) by lia.
    replace (i+Zpos n+Zpos n) with (i+2*Zpos n) by lia.
    rewrite !IHn. cbn [map]. now rewrite first_one.
  - replace (Pos.to_nat (xO n)) with (Pos.to_nat n + Pos.to_nat n)%nat by lia.
    rewrite ranks_add,map_app,firstResult_app.
    replace (Z.of_nat (Pos.to_nat n)) with (Zpos n) by lia. now rewrite !IHn.
  - rewrite singleton_rank. apply eq_sym,first_one.
Qed.
Theorem helper_sequence s i body env : visitPure s i body env =
  firstResult (map (fun j => body (bindPure env i (atRank s j)))
                   (ranks 0 (Z.to_nat (count s)))).
Proof. unfold visitPure. destruct (count s);try reflexivity. apply helper_order. Qed.
Theorem falls_through_iff xs : firstResult xs = Some None <->
  Forall (fun x => x = Some None) xs.
Proof.
  induction xs as [|[[v|]|] xs IH];cbn [firstResult].
  { split;auto. }
  all: try rewrite Forall_cons_iff; intuition congruence.
Qed.
Theorem stops_at_first xs v : v <> Some None ->
  (firstResult xs = v <-> exists before after,
   xs = before ++ v::after /\ Forall (fun x => x = Some None) before).
Proof.
  intro N. split.
  - induction xs as [|a xs IH];[cbn;congruence|].
    destruct a as [[x|]|];cbn [firstResult];intro H.
    + exists [],xs. subst. auto.
    + destruct (IH H) as [b [e [-> F]]]. exists (Some None::b),e.
      split;[reflexivity|constructor;auto].
    + exists [],xs. subst. auto.
  - intros [b [e [-> F]]]. rewrite firstResult_app,(proj2 (falls_through_iff _) F).
    destruct v as [[x|]|];congruence || reflexivity.
Qed.
