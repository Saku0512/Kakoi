(* Per-path permissions. Field IDs and array offsets are resolved by the
   shape at their parent. A row records only the limits introduced there. *)
From Coq Require Import List Bool Arith Lia ZArith.
Require Import Kakoi Domains Effects.
Import ListNotations.
Set Implicit Arguments.

Definition path := list nat.
Record entry := Entry { atPath : path ; own : limits ; due : list nat }.
Definition layout := list entry.
Fixpoint prefix (p q : path) :=
  match p,q with
  | [],_ => true | _::_,[] => false
  | x::xs,y::ys => Nat.eqb x y && prefix xs ys
  end.
Lemma prefix_exact p q : prefix p q = true <-> exists z, q = p ++ z.
Proof.
  revert q. induction p as [|x p IH]; intros [|y q]; cbn.
  - split; [eexists|]; auto.
  - split; [eexists|]; auto.
  - split; [discriminate|intros [z E]; discriminate].
  - rewrite andb_true_iff, Nat.eqb_eq, IH. split.
    + intros [E [z H]]. subst. eauto.
    + intros [z H]. inversion H. subst. eauto.
Qed.
Definition overlaps p e := prefix p (atPath e) || prefix (atPath e) p.
Definition affected p e :=
  (exists z, atPath e = p ++ z) \/ (exists z, p = atPath e ++ z).
Definition gather (f : entry -> list nat) p (m : layout) :=
  flat_map f (filter (overlaps p) m).
Theorem gather_exact f p m i :
  In i (gather f p m) <-> exists e, In e m /\ affected p e /\ In i (f e).
Proof.
  unfold gather, affected. rewrite in_flat_map. split.
  - intros [e [H D]]. apply filter_In in H. destruct H as [M O].
    unfold overlaps in O. rewrite orb_true_iff, !prefix_exact in O. eauto 8.
  - intros [e [M [O D]]]. exists e. split; auto. apply filter_In. split; auto.
    unfold overlaps. rewrite orb_true_iff, !prefix_exact. exact O.
Qed.
Definition allWrites (m : layout) := flat_map (fun e => writes (own e)) m.
Definition deadline (m : layout) :=
  fold_right (fun e d => earliest (expiry (own e)) d) None m.
Theorem deadline_exact t m : before t (deadline m) = true <->
  forall e, In e m -> before t (expiry (own e)) = true.
Proof.
  induction m as [|e m IH]; cbn [deadline fold_right In].
  - split; [contradiction|reflexivity].
  - rewrite before_earliest, IH. firstorder congruence.
Qed.
Definition selected p m v indexDeadline :=
  Packet v (Limits (gather (fun e => reads (own e)) p m)
                   (gather (fun e => writes (own e)) p m)
                   (earliest (deadline m) indexDeadline)) (gather due p m).
Definition observePath s p m v d := deliver Observe (selected p m v d) s.
Theorem observation_exact s p m v d w t :
  observePath s p m v d = ok (w,t) ->
  raw w = v /\ owed w = [] /\
  before (now s) d = true /\
  (forall e, In e m -> before (now s) (expiry (own e)) = true) /\
  forall i, let requested := exists e, In e m /\ affected p e /\ In i (due e) in
    (requested -> budget s i = S (budget t i)) /\
    (~requested -> budget s i = budget t i).
Proof.
  unfold observePath, deliver, selected. cbn [rights expiry owed].
  destruct (before _ _) eqn:H; try discriminate.
  destruct (charge _ _) eqn:C; try discriminate. intro E. inversion E; subst.
  apply before_earliest in H. rewrite deadline_exact in H.
  split; [reflexivity|]. split; [reflexivity|]. split; [apply H|].
  split; [apply H|]. intro i. cbv zeta. rewrite <- gather_exact.
  eapply charge_exact. exact C.
Qed.

(* A constructor with multiple occurrences of a shared counter may have
   already read only some of them. Storage resets each occurrence. *)
Definition resetReceipt e := Entry (atPath e) (own e) (reads (own e)).
Lemma stored_reads p m :
  gather due p (map resetReceipt m) = gather (fun e => reads (own e)) p m.
Proof.
  induction m as [|e m IH]; [reflexivity|].
  unfold gather in *. cbn [map filter]. change (overlaps p (resetReceipt e)) with (overlaps p e).
  destruct (overlaps _ _); cbn [flat_map]; now rewrite IH.
Qed.

(* Match by the exact old path. Keep all new rows, release only missing
   old rows. Preserve the old effective deadline even after shrinking. *)
Definition survives (new : layout) e :=
  existsb (fun n => if list_eq_dec Nat.eq_dec (atPath e) (atPath n)
                    then true else false) new.
Lemma survives_exact new e : survives new e = true <->
  exists n, In n new /\ atPath e = atPath n.
Proof.
  unfold survives. rewrite existsb_exists. split; intros [n [I E]];
    exists n; split; auto; destruct list_eq_dec; congruence.
Qed.
Definition timer old := Entry [] (Limits [] [] (deadline old)) [].
Definition retainedRows old new := filter (survives new) old.
Definition replacement old new :=
  timer old :: map resetReceipt (retainedRows old new ++ new).
Lemma retained_exact e old new :
  In e (retainedRows old new) <->
  In e old /\ exists n, In n new /\ atPath e = atPath n.
Proof. unfold retainedRows. rewrite filter_In, survives_exact. reflexivity. Qed.
Theorem no_extension t old new :
  before t (deadline (replacement old new)) = true <->
  before t (deadline old) = true /\ before t (deadline new) = true.
Proof.
  unfold replacement. rewrite !deadline_exact. split.
  - intro H. split.
    + apply deadline_exact. apply (H (timer old)). left. reflexivity.
    + intros e I. apply (H (resetReceipt e)). right. apply in_map.
      apply in_or_app. auto.
  - intros [O N] e [E|I].
    + subst. apply (proj2 (deadline_exact t old)). exact O.
    + apply in_map_iff in I. destruct I as [x [E M]]. subst.
      apply in_app_or in M. destruct M as [M|M]; [apply retained_exact in M; apply (O x); tauto|apply (N x); auto].
Qed.

Definition commit t b old new :=
  if before t (earliest (deadline old) (deadline new)) then
    match charge (allWrites old) b with
    | Some c => (true,c,replacement old new) | None => (false,b,old) end
  else (false,b,old).
Theorem commit_atomic t b old new :
  commit t b old new = (false,b,old) \/
  exists c, commit t b old new = (true,c,replacement old new) /\
    before t (deadline (replacement old new)) = true /\
    forall i, let outgoing := exists e, In e old /\ In i (writes (own e)) in
      (outgoing -> b i = S (c i)) /\ (~outgoing -> b i = c i).
Proof.
  unfold commit. destruct (before _ _) eqn:D; [|auto].
  destruct (charge _ _) as [c|] eqn:C; [|auto].
  right. exists c. split; [reflexivity|]. split.
  - apply no_extension. apply before_earliest. exact D.
  - intro i. cbv zeta. pose proof (charge_exact _ _ C i) as E.
    unfold allWrites in E. rewrite !in_flat_map in E. exact E.
Qed.

(* Statically known field and index chains. Traverse without observing
   intermediate nodes. Index expressions with effects are a separate case. *)
Inductive segment := Key (field : nat) | Offset (index : nat).
Definition address (s : segment) := match s with Key k | Offset k => k end.
Definition projectOne s v := match s with
  | Key k => unaryEval (Field k) v
  | Offset i => pairEval Index v (Int (Z.of_nat i)) end.
Fixpoint project (ss : list segment) v :=
  match ss with [] => ok v | s::r => bind (projectOne s v) (project r) end.
Inductive projects : list segment -> sort -> sort -> Prop :=
| Here A : projects [] A A
| AtField k ss A B : projects ss A B -> projects (Key k::ss) (hasField k A) B
| AtItem i ss A B : projects ss A B -> projects (Offset i::ss) (vector A) B
| AtRune i : projects [Offset i] strings runes.
Lemma project_safe ss A B : projects ss A B -> forall v, A v -> safe B (project ss v).
Proof.
  induction 1; intros v V; cbn [project projectOne]; [assumption| | |].
  - eapply bind_safe; [eapply unary_safe; [apply SelectField|exact V]|apply IHprojects].
  - eapply bind_safe; [eapply pair_safe; [apply ReadItem|exact V|eexists; reflexivity]|apply IHprojects].
  - eapply bind_safe; [eapply pair_safe; [apply ReadRune|exact V|eexists; reflexivity]|].
    intros. assumption.
Qed.
Definition inspect s m ss v :=
  if before (now s) (deadline m) then
    bind (project ss v) (fun w => observePath s (map address ss) m w None)
  else fail DeadlineReached.
Theorem inspect_safe K s m ss v A B :
  holds K s -> projects ss A B -> A v -> safe (post K B) (inspect s m ss v).
Proof.
  intros W T V. unfold inspect. destruct (before _ _); [|exact Logic.I].
  eapply bind_safe; [apply (project_safe T v V)|]. intros w H.
  unfold observePath. apply deliver_safe. split; assumption.
Qed.

(* Family routing on an integer candidate at a known starting member.
   Counter references are preallocated. Only the final member contributes
   restrictions, even if several other members have been visited. *)
Definition tagged f : sort := fun v =>
  exists i z, v = FamilyData i z /\ Families.member f i z = true /\ Families.familyCheck f z = true.
Definition evolve s f i fuel (rules : nat -> limits) (p : packet) : answer :=
  if before (now s) (expiry (rights p)) then
    match raw p with
    | Int z => bind (Families.resolve f z i fuel []) (fun r =>
      match r with
      | Tagged j w =>
        let l := rules j in
        let lim := combine (rights p) l in
        if before (now s) (expiry lim)
        then ret (Packet (FamilyData j w) lim (owed p ++ reads l)) s
        else fail DeadlineReached
      | _ => stuck end)
    | _ => stuck end
  else fail DeadlineReached.
Theorem evolve_safe K s f i fuel rules p : holds K s -> ints (raw p) ->
  safe (post K (tagged f)) (evolve s f i fuel rules p).
Proof.
  intros W [z Z]. unfold evolve. rewrite Z. destruct (before _ _); [|exact Logic.I].
  eapply bind_safe; [apply Families.route_safe|].
  intros r [j [w [E [M F]]]]. subst. destruct (before _ _); [|exact Logic.I].
  split; [exists j,w; auto|exact W].
Qed.
