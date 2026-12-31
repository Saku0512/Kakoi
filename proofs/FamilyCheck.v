(* Draft 0.2. One explicit family of ordinary int intervals. The declaration
   registry can be in any order. An ordinary union never installs a router. *)
From Coq Require Import List ZArith Bool Lia.
Require Import Kakoi Surface Frontend.
Import ListNotations Families.
Set Implicit Arguments.
Open Scope nat_scope.

Inductive side := Stop | Cap | Jump (target : nat).
Record row := Row {
  key : nat ; lo : Z ; hi : Z ; below : side ; above : side
}.

Definition branch : parser (bool * side) := fun ts =>
  match ts with
  | dir :: PolicyArrow :: a =>
    let finish := fun s rest =>
      match dir with
      | Under => Some ((false,s),rest)
      | Over => Some ((true,s),rest)
      | _ => None end in
    match a with
    | StrictKw :: Semi :: rest => finish Stop rest
    | ClampKw :: Semi :: rest => finish Cap rest
    | EvolveKw :: Lp :: Id t :: Rp :: Semi :: rest => finish (Jump t) rest
    | _ => None end
  | _ => None end.

Definition sides : parser (side * side) := fun ts =>
  match ts with
  | Semi :: rest => Some ((Stop,Stop),rest)
  | Lc :: body =>
    match branch body with
    | Some ((d,s),Rc :: Semi :: rest) =>
      Some ((if d then (Stop,s) else (s,Stop)),rest)
    | Some ((d,s),more) =>
      match branch more with
      | Some ((e,t),Rc :: Semi :: rest) =>
        if Bool.eqb d e then None
        else Some ((if d then (t,s) else (s,t)),rest)
      | _ => None end
    | _ => None end
  | _ => None end.

Definition parseRow : parser row := fun ts =>
  match intervalHead ts with
  | Some ((k,l,h),body) =>
    match sides body with
    | Some ((a,b),rest) => Some (Row k l h a b,rest)
    | _ => None end
  | _ => None end.

Inductive form := Ordinary | TaggedFamily.
Fixpoint tailNames ts : option (list nat) :=
  match ts with
  | [Semi] => Some []
  | Bar :: Id i :: rest => option_map (cons i) (tailNames rest)
  | _ => None end.
Definition parseGroup ts :=
  match ts with
  | kw :: Id t :: IsKw :: Id i :: Bar :: Id j :: rest =>
    match kw, tailNames rest with
    | Ty, Some ids => Some (Ordinary,t,i::j::ids)
    | FamilyKw, Some ids => Some (TaggedFamily,t,i::j::ids)
    | _,_ => None end
  | _ => None end.

Definition names rs := map key rs.
Definition present i rs := existsb (Nat.eqb i) (names rs).
Definition chooseRow rs i :=
  find (fun r => Nat.eqb i (key r)) rs.
Fixpoint selectRows rs ids :=
  match ids with
  | [] => Some []
  | i::more =>
    match chooseRow rs i, selectRows rs more with
    | Some r, Some rest => Some (r::rest)
    | _,_ => None end end.

Lemma selected_names rs ids rows :
  selectRows rs ids = Some rows -> names rows = ids /\ incl rows rs.
Proof.
  revert rows. induction ids as [|i ids IH]; intros rows H; cbn in H.
  - inversion H; subst. split; [reflexivity|intros x E; inversion E].
  - unfold chooseRow in H. destruct (find _ rs) as [r|] eqn:F; try discriminate.
    destruct (selectRows rs ids) as [more|] eqn:M; inversion H; subst.
    apply find_some in F as [A B]. apply Nat.eqb_eq in B.
    destruct (IH more eq_refl) as [C D].
    split; [cbn; f_equal; auto|]. intros x [<-|E]; auto.
Qed.

Definition sideOK rs i s :=
  match s with
  | Jump j => negb (Nat.eqb i j) && present j rs
  | _ => true end.
Definition apart r s :=
  Nat.eqb (key r) (key s) || (hi r <? lo s)%Z || (hi s <? lo r)%Z.
Definition rowOK rs r :=
  (lo r <=? hi r)%Z && sideOK rs (key r) (below r) &&
  sideOK rs (key r) (above r) && forallb (apart r) rs.

Definition points s j :=
  match s with Jump k => Nat.eqb k j | _ => false end.
Definition edge r s :=
  points (below r) (key s) || points (above r) (key s).
Definition adjacent r s := edge r s || edge s r.
Definition rowEq (r s : row) : {r=s}+{r<>s}.
Proof. decide equality; try apply Z.eq_dec; decide equality; apply Nat.eq_dec. Defined.
Definition expand rs seen :=
  nodup rowEq (filter (fun s => existsb (fun r => adjacent r s) seen) rs ++ seen).
Fixpoint visit rs fuel seen :=
  match fuel with
  | 0 => seen
  | S k => visit rs k (expand rs seen) end.

Inductive linkedBy (rs : list row) (start : row) : row -> Prop :=
| AtStart : linkedBy rs start start
| Via r s : linkedBy rs start r -> In s rs -> adjacent r s = true ->
            linkedBy rs start s.
Lemma visit_sound rs fuel root seen :
  (forall r, In r seen -> linkedBy rs root r) ->
  forall s, In s (visit rs fuel seen) -> linkedBy rs root s.
Proof.
  revert seen. induction fuel; cbn; intros seen H; [exact H|].
  apply IHfuel. intros s E. unfold expand in E. rewrite nodup_In, in_app_iff in E.
  destruct E as [E|E]; [|auto]. apply filter_In in E as [S A].
  apply existsb_exists in A as [r [R B]]. eapply Via; eauto.
Qed.

Definition connected rs :=
  match rs with
  | [] => false
  | root :: _ =>
    let seen := visit rs (length rs) [root] in
    forallb (fun r => if in_dec rowEq r seen then true else false) rs end.
Lemma connected_sound root rest :
  connected (root::rest) = true ->
  forall s, In s (root::rest) -> linkedBy (root::rest) root s.
Proof.
  unfold connected. rewrite forallb_forall. intros H s S. specialize (H s S).
  destruct (in_dec rowEq s _) as [E|]; [|discriminate].
  eapply visit_sound; [|exact E]. intros r [<-|F]; [constructor|inversion F].
Qed.

Definition familyOK rs :=
  (2 <=? length rs) && distinct (names rs) && forallb (rowOK rs) rs && connected rs.
Definition contains r z := ((lo r <=? z) && (z <=? hi r))%Z.
Definition matches rs i z := existsb (fun r => Nat.eqb i (key r) && contains r z) rs.
Definition act (boundary : Z) s :=
  match s with Stop => Reject | Cap => Replace boundary | Jump j => Forward j end.
Definition direct rs i z :=
  match chooseRow rs i with
  | None => Reject
  | Some r => if (z <? lo r)%Z then act (lo r) (below r) else act (hi r) (above r)
  end.
Definition router rs test := Family (matches rs) test (direct rs).


Lemma checked_rows rs : familyOK rs = true ->
  2 <= length rs /\ NoDup (names rs) /\
  (forall r, In r rs -> rowOK rs r = true) /\ connected rs = true.
Proof.
  unfold familyOK. rewrite !andb_true_iff, Nat.leb_le, forallb_forall.
  intros [[[N D] R] C]. auto using distinct_valid.
Qed.
Lemma match_witness rs i z : matches rs i z = true ->
  exists r, In r rs /\ i = key r /\ (lo r <= z <= hi r)%Z.
Proof.
  unfold matches. rewrite existsb_exists. intros [r [E M]].
  unfold contains in M. rewrite !andb_true_iff, Nat.eqb_eq, !Z.leb_le in M.
  exists r. tauto.
Qed.
Theorem checked_disjoint rs test : familyOK rs = true -> disjoint (router rs test).
Proof.
  intro F. destruct (checked_rows rs F) as [_ [_ [R _]]].
  intros i j z A B.
  destruct (match_witness rs i z A) as [r [U [-> L]]].
  destruct (match_witness rs j z B) as [s [V [-> H]]].
  specialize (R r U). unfold rowOK in R. apply andb_true_iff in R as [_ P].
  rewrite forallb_forall in P. specialize (P s V). unfold apart in P.
  rewrite !orb_true_iff, Nat.eqb_eq, !Z.ltb_lt in P. lia.
Qed.
Lemma side_target rs i s z j :
  sideOK rs i s = true -> act z s = Forward j -> i <> j /\ In j (names rs).
Proof.
  destruct s; try discriminate. cbn. unfold present.
  rewrite andb_true_iff, negb_true_iff, Nat.eqb_neq, existsb_exists.
  intros [N [k [K E]]] H. apply Nat.eqb_eq in E. inversion H; subst. auto.
Qed.
Theorem forward_stays_inside rs i z j :
  familyOK rs = true -> direct rs i z = Forward j -> i <> j /\ In j (names rs).
Proof.
  intros F. destruct (checked_rows rs F) as [_ [_ [R _]]].
  unfold direct, chooseRow. destruct (find _ rs) as [r|] eqn:E; [|discriminate].
  apply find_some in E as [U I]. apply Nat.eqb_eq in I. subst i.
  specialize (R r U). unfold rowOK in R. rewrite !andb_true_iff in R.
  destruct R as [[[_ A] B] _]. destruct (z <? lo r)%Z; eapply side_target; eauto.
Qed.

(* Read the entire bundle. Require exactly the declared members, but
   reorder them into the family declaration's order before membership. *)
Definition install db ts :=
  match parseGroup ts with
  | Some (TaggedFamily,t,ids) =>
    match selectRows db ids with
    | Some rs =>
      if distinct (names db) && negb (present t db) &&
         Nat.eqb (length db) (length rs) && familyOK rs
      then Some rs else None
    | None => None end
  | _ => None end.
Fixpoint collect fuel db ts :=
  match fuel with
  | 0 => None
  | S k =>
    match parseRow ts with
    | Some (r,rest) => collect k (r::db) rest
    | None => install db ts end end.
Definition loadFamily ts := collect (S (length ts)) [] ts.

Lemma install_sound db ts rs : install db ts = Some rs ->
  familyOK rs = true /\
  exists t, parseGroup ts = Some (TaggedFamily,t,names rs) /\
            incl rs db /\ ~ In t (names db).
Proof.
  unfold install. destruct (parseGroup ts) as [[[k t] ids]|] eqn:G; try discriminate.
  destruct k; try discriminate.
  destruct (selectRows db ids) as [rows|] eqn:S; try discriminate.
  destruct (_ && familyOK rows) eqn:E; inversion 1; subst.
  apply selected_names in S as [C D]. rewrite !andb_true_iff in E.
  destruct E as [[[_ T] _] F]. split; [exact F|].
  exists t. rewrite C. repeat split; auto.
  intro I. apply negb_true_iff in T. unfold present in T.
  assert (existsb (Nat.eqb t) (names db) = true).
  { apply existsb_exists. exists t. auto using Nat.eqb_refl. }
  congruence.
Qed.

Theorem loaded_checked ts rs : loadFamily ts = Some rs -> familyOK rs = true.
Proof.
  unfold loadFamily. generalize (S (length ts)) as fuel.
  intros fuel. generalize (@nil row) as db. revert ts.
  induction fuel; intros ts db H; [discriminate|].
  cbn in H. destruct (parseRow ts) as [[r more]|] eqn:P.
  - eapply IHfuel; eauto.
  - exact (proj1 (install_sound db ts H)).
Qed.

Theorem loaded_connected ts root rest :
  loadFamily ts = Some (root::rest) ->
  forall r, In r (root::rest) -> linkedBy (root::rest) root r.
Proof.
  intro E. apply connected_sound. apply loaded_checked in E.
  apply checked_rows in E. tauto.
Qed.

(* Set membership ignores actions. A union returns only an integer. *)
Definition ordinaryValue db ts z :=
  match parseGroup ts with
  | Some (Ordinary,_,ids) =>
    match selectRows db ids with
    | Some rs => if existsb (fun r => contains r z) rs then Some (I z) else None
    | _ => None end
  | _ => None end.
Theorem ordinary_untagged db ts z v :
  ordinaryValue db ts z = Some v -> v = I z /\ install db ts = None.
Proof.
  unfold ordinaryValue, install.
  destruct (parseGroup ts) as [[[k t] ids]|]; try discriminate.
  destruct k; try discriminate. destruct (selectRows db ids); try discriminate.
  destruct (existsb _ _); inversion 1; auto.
Qed.

(* First activation tests membership without invoking any boundary.
   A pending update must supply an actual member as its origin. *)
Definition activate rs test z : result value :=
  match find (fun r => contains r z) rs with
  | Some r => commit (router rs test) (key r) z
  | None => fail CorrectionFailed end.
Definition advance rs test i z :=
  if present i rs then Families.resolve (router rs test) z i (length rs) []
  else fail CorrectionFailed.
(* A failed route never replaces the destination cell. In particular a
   repeated visit is detected while the candidate is still temporary. *)
Definition atomicAdvance rs test i z (old : value) :=
  match advance rs test i z with
  | ok next => next
  | _ => old
  end.
Lemma failed_advance_preserves rs test i z old :
  advance rs test i z = fail CorrectionFailed ->
  atomicAdvance rs test i z old = old.
Proof. unfold atomicAdvance. now intros ->. Qed.
Definition uniqueResult rs test v :=
  exists i z, v = Tagged i z /\ matches rs i z = true /\ test z = true /\
    (forall j, matches rs j z = true -> j = i).
Lemma unique_success rs test v :
  familyOK rs = true -> belongs (router rs test) v -> uniqueResult rs test v.
Proof.
  intros F [i [z [E [A B]]]]. exists i,z. repeat split; auto.
  intros j M. exact (checked_disjoint rs test F j i z M A).
Qed.
Theorem activation_unique ts rs test z v :
  loadFamily ts = Some rs -> activate rs test z = ok v -> uniqueResult rs test v.
Proof.
  intros E. apply loaded_checked in E. unfold activate.
  destruct (find _ rs) as [r|]; [|discriminate]. intro H.
  pose proof (commit_safe (router rs test) (key r) z) as A.
  rewrite H in A. now apply unique_success.
Qed.
Theorem transition_unique ts rs test i z v :
  loadFamily ts = Some rs -> advance rs test i z = ok v -> uniqueResult rs test v.
Proof.
  intros E. apply loaded_checked in E. unfold advance.
  destruct (present i rs); [|discriminate]. intro H.
  pose proof (route_safe (router rs test) z (length rs) i []) as A.
  rewrite H in A. now apply unique_success.
Qed.

Lemma matching_row rs r z :
  In r rs -> contains r z = true -> matches rs (key r) z = true.
Proof.
  intros R C. apply existsb_exists. exists r.
  split; [exact R|]. now rewrite Nat.eqb_refl.
Qed.

(* Membership alone determines first activation. Even a clamp cannot
   admit an out-of-set payload without a starting tag. *)
Theorem activation_iff rs test z :
  (exists v, activate rs test z = ok v) <->
  existsb (fun r => contains r z) rs = true /\ test z = true.
Proof.
  unfold activate. destruct (find _ rs) as [r|] eqn:E.
  - apply find_some in E as [R C].
    assert (B : existsb (fun s => contains s z) rs = true).
    { apply existsb_exists. exists r. auto. }
    unfold commit. cbn. rewrite B, (matching_row rs r z R C).
    destruct (test z); cbn.
    + split; [auto|intros; eexists; reflexivity].
    + split; [intros [v H]; discriminate|intros [_ H]; discriminate].
  - split; [intros [v H]; discriminate|].
    intros [B _]. apply existsb_exists in B as [r [R C]].
    pose proof (find_none _ _ E r R). congruence.
Qed.
