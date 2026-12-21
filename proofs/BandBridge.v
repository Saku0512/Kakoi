From Coq Require Import List Bool Arith ZArith Lia.
Require Import Kakoi FamilyCheck DraftChoices.
Import ListNotations.
Open Scope nat_scope.
Definition policyOf a :=
  match a with Stop => Refuse | Cap => Clamp | Jump j => Evolve j end.
Definition view r := Band (key r) (lo r) (hi r) (policyOf (below r)) (policyOf (above r)).
Definition move a := match a with Final v => Families.Replace v | Continue j => Families.Forward j end.
Lemma view_keys rs : map tag (map view rs) = names rs.
Proof. rewrite map_map. reflexivity. Qed.
Lemma corresponds rs i z :
  matches rs i z = true <->
  exists r, In r (map view rs) /\ tag r = i /\ fitsBand r z.
Proof.
  split.
  - intro E. apply match_witness in E as [r [R [-> H]]]. exists (view r).
    split;[apply in_map,R|split;[reflexivity|exact H]].
  - intros [r [R [<- H]]]. apply in_map_iff in R as [x [<- X]].
    unfold matches. apply existsb_exists. exists x. split;[exact X|].
    cbn [tag view]. unfold contains. now rewrite Nat.eqb_refl,andb_true_l,andb_true_iff,!Z.leb_le.
Qed.
Lemma find_member rs r : NoDup (names rs) -> In r rs -> chooseRow rs (key r) = Some r.
Proof.
  unfold chooseRow,names. induction rs as [|a rs IH];[contradiction || intros _ H;contradiction|].
  cbn [map find]. inversion 1;subst. intros [<-|R];[now rewrite Nat.eqb_refl|].
  destruct (Nat.eqb _ _) eqn:E;[|auto]. apply Nat.eqb_eq in E.
  exfalso. match goal with H : ~In _ _ |- _ => apply H;rewrite <- E;apply in_map,R end.
Qed.
Lemma act_exact v a d : act v a = move d <-> respond v (policyOf a) d.
Proof.
  destruct a,d;cbn [act move policyOf];split;inversion 1;subst;try constructor;auto.
Qed.
Lemma row_step rs test z r d :
  familyOK rs = true -> In r rs ->
  (Families.travel (router rs test) z (key r) = move d <->
    ((fitsBand (view r) z /\ d = Final z) \/
    ((z < lo r)%Z /\ respond (lo r) (policyOf (below r)) d) \/
    ((hi r < z)%Z /\ respond (hi r) (policyOf (above r)) d))).
Proof.
  intros K R. destruct (checked_rows rs K) as [_ [N [A _]]].
  specialize (A r R). unfold rowOK in A. rewrite !andb_true_iff,Z.leb_le in A.
  unfold Families.travel,router. cbn [Families.member Families.route].
  unfold direct. rewrite (find_member rs r N R).
  assert (M:matches rs (key r) z = true <-> (lo r <= z <= hi r)%Z).
  { split.
    - intro X. apply match_witness in X as [q [Q [E B]]].
      pose proof (find_member rs q N Q) as F. rewrite <- E,(find_member rs r N R) in F.
      inversion F;subst;auto.
    - intro X. apply corresponds. exists (view r). split;[apply in_map,R|split;[reflexivity|exact X]]. }
  unfold fitsBand. cbn [lower upper view]. rewrite <- !act_exact.
  destruct (matches rs (key r) z) eqn:E.
  - destruct d;cbn [move];intuition (try congruence;try lia).
  - destruct (z <? lo r)%Z eqn:L;rewrite ?Z.ltb_lt,?Z.ltb_ge in L;intuition lia.
Qed.
Theorem next_exact rs test z i d :
  familyOK rs = true ->
  (Families.travel (router rs test) z i = move d <-> nextBand (map view rs) z i d).
Proof.
  intro K. split.
  - intro E. assert (I:In i (names rs)).
    { unfold Families.travel,router in E. cbn [Families.member Families.route] in E.
      destruct (matches rs i z) eqn:M.
      - apply match_witness in M as [r [R [-> _]]]. apply in_map,R.
      - unfold direct,chooseRow in E. destruct (find _ _) eqn:F;[|destruct d;discriminate].
        apply find_some in F as [R B]. apply Nat.eqb_eq in B. subst. apply in_map,R. }
    apply in_map_iff in I as [r [<- R]].
    apply (proj1 (row_step rs test z r d K R)) in E.
    destruct E as [[A ->]|[[B H]|[B H]]].
    + apply Stay with (view r);[apply in_map,R|reflexivity|assumption].
    + apply Below with (view r);[apply in_map,R|reflexivity|exact B|exact H].
    + apply Above with (view r);[apply in_map,R|reflexivity|exact B|exact H].
  - intros S. inversion S;subst;match goal with
    | H: In _ (map view rs) |- _ =>
      apply in_map_iff in H as [x [<- X]];apply (proj2 (row_step rs test z x _ K X))
    end;cbn [view lower upper under over] in *;tauto.
Qed.
Lemma route_derivation rs test z n seen i j v :
  familyOK rs = true ->
  Families.resolve (router rs test) z i n seen = ok (Tagged j v) ->
  journey (map view rs) (fun a => test a = true) z seen i j v.
Proof.
  intros K. revert seen i. induction n;intros seen i E;cbn [Families.resolve] in E;[discriminate|].
  destruct (in_dec _ _ _);[discriminate|].
  destruct (Families.travel _ _ _) eqn:T;try discriminate.
  - eapply Forward;[assumption|apply (proj1 (next_exact rs test z i (Continue _) K) T)|apply IHn,E].
  - unfold Families.commit in E. cbn [router Families.member Families.familyCheck] in E.
    destruct (_ && _) eqn:M;inversion E;subst. apply andb_true_iff in M as [A B].
    apply Finish;[assumption|apply (proj1 (next_exact rs test z _ (Final v) K) T)|apply corresponds,A|exact B].
Qed.
Lemma execute_journey rs test z seen i j v :
  familyOK rs = true ->
  journey (map view rs) (fun a => test a = true) z seen i j v ->
  forall n, NoDup seen -> incl seen (names rs) -> length rs <= length seen + n ->
    Families.resolve (router rs test) z i n seen = ok (Tagged j v).
Proof.
  intros K H. induction H;intros n N I B.
  all: assert (U:In i (names rs)) by (rewrite <- view_keys;eapply visits_member;eassumption);
       assert (D:NoDup (i::seen)) by (constructor;assumption);
       assert (L:incl (i::seen) (names rs)) by (apply incl_cons;auto);
       pose proof (NoDup_incl_length D L) as G;unfold names in G;
       rewrite length_map in G;cbn [length] in G;
       destruct n;[lia|];cbn [Families.resolve];destruct (in_dec _ _ _);[contradiction|].
  - rewrite (proj2 (next_exact rs test z i (Final v) K) H0).
    unfold move,Families.commit. cbn [router Families.member Families.familyCheck].
    rewrite (proj2 (corresponds rs i v) H1),H2. reflexivity.
  - rewrite (proj2 (next_exact rs test z i (Continue j) K) H0).
    apply IHjourney;auto. cbn [length]. lia.
Qed.
Theorem transition_exact rs test i z j v :
  familyOK rs = true -> (advance rs test i z = ok (Tagged j v) <->
    journey (map view rs) (fun a => test a = true) z [] i j v).
Proof.
  intro K. unfold advance. split.
  - destruct (present _ _);[apply route_derivation,K|discriminate].
  - intro H. assert (P:present i rs = true).
    { unfold present. apply existsb_exists. exists i. split;[|apply Nat.eqb_refl].
      rewrite <- view_keys. inversion H;subst;eapply visits_member;eassumption. }
    rewrite P. apply execute_journey;auto;[constructor|intros x E;inversion E].
Qed.
Lemma routes_total f z n i seen :
  Families.resolve f z i n seen = fail CorrectionFailed \/
  exists j v, Families.resolve f z i n seen = ok (Tagged j v).
Proof.
  revert i seen. induction n;intros;cbn [Families.resolve];[auto|].
  destruct (in_dec _ _ _);[auto|]. destruct (Families.travel _ _ _);[auto|apply IHn|].
  unfold Families.commit. destruct (_ && _);eauto.
Qed.
Theorem failed_transition rs test i z : familyOK rs = true ->
  (advance rs test i z = fail CorrectionFailed <->
    forall j v, ~journey (map view rs) (fun a => test a = true) z [] i j v).
Proof.
  intro K. split.
  - intros F j v J. apply (proj2 (transition_exact rs test i z j v K)) in J. congruence.
  - intros H. assert (A:forall j v, advance rs test i z <> ok (Tagged j v)).
    { intros j v E. apply (H j v). apply transition_exact;auto. }
    unfold advance in *. destruct (present i rs);[|auto].
    destruct (routes_total (router rs test) z (length rs) i []) as [F|[j [v E]]];[auto|].
    contradiction (A j v).
Qed.
Theorem start_exact rs test i z :
  familyOK rs = true -> (activate rs test z = ok (Tagged i z) <->
    starts (map view rs) (fun x => test x = true) z i).
Proof.
  intro K. unfold activate,starts,Families.commit. cbn [router Families.member Families.familyCheck].
  rewrite <- corresponds. destruct (find _ _) as [r|] eqn:F.
  - assert (A:matches rs (key r) z = true).
    { apply find_some in F as [R M]. unfold matches. apply existsb_exists.
      exists r. rewrite Nat.eqb_refl. auto. }
    rewrite A,andb_true_l. split.
    + destruct (test z);inversion 1;subst;auto.
    + intros [I T]. pose proof (checked_disjoint rs test K _ _ _ A I) as E.
      now rewrite T,E.
  - split;[discriminate|]. intros [M _]. apply match_witness in M as [r [R [_ B]]].
    apply find_none with (x:=r) in F;[|assumption]. unfold contains in F.
    rewrite andb_false_iff,!Z.leb_gt in F. lia.
Qed.
