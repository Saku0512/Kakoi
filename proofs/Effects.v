(* Runtime operations of the effectful expression calculus. *)
From Coq Require Import List Bool Arith Lia.
Require Import Kakoi Domains.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Record limits := Limits {
  reads : list nat ; writes : list nat ; expiry : option nat
}.
Definition free := Limits [] [] None.
Definition earliest (x y : option nat) :=
  match x,y with
  | None,z | z,None => z | Some a,Some b => Some (Nat.min a b)
  end.
Definition combine (a b : limits) :=
  Limits (reads a ++ reads b) (writes a ++ writes b)
         (earliest (expiry a) (expiry b)).
Definition terminalLimits a := Limits [] [] (expiry a).
Definition restricted a :=
  match reads a, writes a, expiry a with [],[],None => false | _,_,_ => true end.
Lemma before_earliest t a b :
  before t (earliest a b) = true <-> before t a = true /\ before t b = true.
Proof.
  destruct a,b; cbn [earliest before]; try tauto.
  rewrite !Nat.ltb_lt. lia.
Qed.
Lemma retained a b i :
  In i (reads (combine a b)) <-> In i (reads a) \/ In i (reads b).
Proof. apply in_app_iff. Qed.

Record packet := Packet { raw : datum ; rights : limits ; owed : list nat }.
(* Every stored occurrence owes a new read. Only a temporary can carry
   the receipt for work already charged in this evaluation. *)
Definition Box v l := Packet v l (reads l).
Definition settled p := Packet (raw p) (rights p) [].
Definition locals := nat -> option packet.
Record state := State {
  slots : locals ; budget : bank ; now : nat ; draws : nat -> nat
}.
Definition newSlots s m := State m (budget s) (now s) (draws s).
Definition paid s b := State (slots s) b (now s) (draws s).
Definition answer := result (packet * state).
Definition ret (v : packet) (s : state) : answer := ok (v,s).
Definition observing (s : state) (p : packet) : answer :=
  if before (now s) (expiry (rights p)) then
    match charge (reads (rights p)) (budget s) with
    | None => fail PermissionDenied
    | Some b => ret (settled p) (paid s b) end
  else fail DeadlineReached.

Inductive access := Observe | Transfer.
Definition load s x a : answer :=
  match slots s x with
  | None => stuck
  | Some p => match a with
    | Observe => observing s p
    | Transfer =>
       if before (now s) (expiry (rights p)) then
         if restricted (rights p)
         then ret (Box (raw p) (rights p)) (newSlots s (update (slots s) x None))
         else ret (Box (raw p) (rights p)) s
       else fail DeadlineReached
    end
  end.
Definition fresh s x (p : packet) l :=
  let v := Box (raw p) (combine (rights p) l) in
  if before (now s) (expiry (rights v))
  then ret (Box Unit free) (newSlots s (update (slots s) x (Some v)))
  else fail DeadlineReached.
Definition replace s x p :=
  match slots s x with
  | None => stuck
  | Some old =>
      if before (now s) (earliest (expiry (rights p)) (expiry (rights old))) then
      match charge (writes (rights old)) (budget s) with
      | None => fail PermissionDenied
      | Some b => fresh (paid s b) x p (rights old)
      end else fail DeadlineReached
  end.
Definition invalidate s x : answer :=
  match slots s x with
  | None => stuck
  | Some old =>
      if before (now s) (expiry (rights old)) then
        match charge (writes (rights old)) (budget s) with
        | None => fail PermissionDenied
        | Some b => ret (Box Unit free) (newSlots (paid s b) (update (slots s) x None))
        end
      else fail DeadlineReached
  end.

Definition unaryRights op a :=
  match op with Matches _ | Member _ => terminalLimits a | _ => a end.
Definition binaryRights op a b :=
  match op with
  | Compare _ => terminalLimits (combine a b)
  | Index => combine a (terminalLimits b)
  | _ => combine a b
  end.
Definition apply1 s op p :=
  if before (now s) (expiry (rights p))
  then bind (unaryEval op (raw p))
         (fun v => ret (Packet v (unaryRights op (rights p))
           (match op with Matches _ | Member _ => [] | _ => owed p end)) s)
  else fail DeadlineReached.
Definition apply2 s op p q :=
  if before (now s) (earliest (expiry (rights p)) (expiry (rights q)))
  then bind (pairEval op (raw p) (raw q))
         (fun v => ret (Packet v (binaryRights op (rights p) (rights q))
           (match op with Compare _ => [] | Index => owed p | _ => owed p ++ owed q end)) s)
  else fail DeadlineReached.
Definition sample (s : state) xs l : answer :=
  match choose xs (draws s 0) with
  | Some v => ret (Box v l)
      (State (slots s) (budget s) (now s) (fun n => draws s (S n)))
  | None => stuck end.
Definition exactChance s tree : answer :=
  match Chance.odds tree with
  | Some q => ret (Box (Ratio q) free) s | None => stuck end.
Definition after (s : state) dt :=
  State (slots s) (budget s) (now s + dt) (draws s).

(* A context describes usable locations. A forgotten unrestricted copy
   may remain physically present without being accessible via the context. *)
Definition scope := nat -> option sort.
Definition holds (K : scope) (s : state) :=
  forall x A, K x = Some A -> exists p, slots s x = Some p /\ A (raw p).
Definition post (K : scope) (A : sort) (v : packet * state) :=
  A (raw (fst v)) /\ holds K (snd v).
Definition void : sort := fun v => v = Unit.
Definition forget K x := update K x None : scope.
Definition mark K x A := update K x (Some A) : scope.
Lemma dropped K s x : holds K s -> holds (forget K x) s.
Proof.
  unfold holds, forget, update. intros W y A E.
  destruct Nat.eq_dec; [discriminate|eauto].
Qed.
Lemma emptied K s x : holds K s ->
  holds (forget K x) (newSlots s (update (slots s) x None)).
Proof.
  unfold holds, forget, newSlots, update. cbn. intros W y A E.
  destruct Nat.eq_dec; [discriminate|eauto].
Qed.
Lemma installed K s x (A : sort) p : holds K s -> A (raw p) ->
  holds (mark K x A) (newSlots s (update (slots s) x (Some p))).
Proof.
  unfold holds, mark, newSlots, update. cbn. intros W V y B E.
  destruct Nat.eq_dec; [inversion E; subst; eauto|eauto].
Qed.
Lemma load_sound K s x A a : holds K s -> K x = Some A ->
  safe (post (match a with Observe => K | Transfer => forget K x end) A)
       (load s x a).
Proof.
  intros W H. destruct (W x _ H) as [p [E V]]. unfold load. rewrite E.
  destruct a.
  - unfold observing. destruct (before _ _); [|exact Logic.I].
    destruct (charge _ _); [split; assumption|exact Logic.I].
  - destruct (before _ _); [|exact Logic.I]. destruct (restricted _); split;
      cbn; auto using dropped, emptied.
Qed.
Lemma fresh_sound K s x (A : sort) p l : holds K s -> A (raw p) ->
  safe (post (mark K x A) void) (fresh s x p l).
Proof.
  intros W V. unfold fresh. destruct (before _ _); [|exact Logic.I].
  split; [reflexivity|]. apply installed; assumption.
Qed.
Lemma replace_sound K s x (A : sort) p : holds K s -> K x = Some A -> A (raw p) ->
  safe (post K void) (replace s x p).
Proof.
  intros W D V. destruct (W x _ D) as [old [E _]]. unfold replace. rewrite E. destruct (before _ _); [|exact Logic.I].
  destruct (charge _ _) as [b|]; [|exact Logic.I].
  pose proof (@fresh_sound K (paid s b) x A p (rights old) W V) as S.
  destruct (fresh _ _ _ _) as [[v t]| |]; cbn in *; try tauto.
  destruct S as [R S]. split; [assumption|]. cbn. intros y B Y.
  apply S. unfold mark, update. destruct Nat.eq_dec; subst; congruence.
Qed.
Lemma invalidate_sound K s x A : holds K s -> K x = Some A ->
  safe (post (forget K x) void) (invalidate s x).
Proof.
  intros W D. destruct (W x _ D) as [p [E _]]. unfold invalidate. rewrite E.
  destruct (before _ _); [|exact Logic.I]. destruct (charge _ _); [|exact Logic.I].
  split; [reflexivity|]. exact (emptied x W).
Qed.


Lemma auto_read s x p v t : slots s x = Some p ->
  load s x Observe = ok (v,t) ->
  v = settled p /\ before (now s) (expiry (rights p)) = true /\
  forall i, (In i (reads (rights p)) -> budget s i = S (budget t i)) /\
            (~ In i (reads (rights p)) -> budget s i = budget t i).
Proof.
  intros E. unfold load, observing. rewrite E. destruct (before _ _); try discriminate.
  destruct (charge _ _) eqn:C; try discriminate. intro R. inversion R; subst.
  split; [reflexivity|]. split; [reflexivity|]. eapply charge_exact; eauto.
Qed.
Lemma auto_move s x p v t : slots s x = Some p ->
  load s x Transfer = ok (v,t) ->
  v = Box (raw p) (rights p) /\ budget t = budget s /\
  slots t x = (if restricted (rights p) then None else Some p).
Proof.
  intros E. unfold load. rewrite E. destruct (before _ _); try discriminate.
  destruct (restricted _); intro R; inversion R; subst; cbn; unfold update;
    try destruct Nat.eq_dec; intuition congruence.
Qed.
Lemma atomic_write s x p old v t : slots s x = Some old ->
  replace s x p = ok (v,t) ->
  slots t x = Some (Box (raw p) (combine (rights p) (rights old))) /\
  forall i, (In i (writes (rights old)) -> budget s i = S (budget t i)) /\
            (~ In i (writes (rights old)) -> budget s i = budget t i).
Proof.
  intros E. unfold replace. rewrite E. destruct (before _ _); try discriminate.
  destruct (charge _ _) eqn:C; try discriminate. unfold fresh.
  destruct (before _ _); try discriminate. intro R. inversion R; subst. split.
  - cbn. unfold update. destruct Nat.eq_dec; congruence.
  - eapply charge_exact; eauto.
Qed.

Lemma unary_sound K s op p A R : signature1 op A R -> holds K s -> A (raw p) ->
  safe (post K R) (apply1 s op p).
Proof.
  intros T W V. unfold apply1. destruct (before _ _); [|exact Logic.I].
  eapply bind_safe; [eapply unary_safe; eauto|]. intros. split; auto.
Qed.
Lemma binary_sound K s op p q A B R :
  signature2 op A B R -> holds K s -> A (raw p) -> B (raw q) ->
  safe (post K R) (apply2 s op p q).
Proof.
  intros T W V U. unfold apply2. destruct (before _ _); [|exact Logic.I].
  eapply bind_safe; [eapply pair_safe; eauto|]. intros. split; auto.
Qed.
Lemma sample_sound K s xs l (A : sort) : holds K s -> xs <> [] -> Forall A xs ->
  safe (post K A) (sample s xs l).
Proof.
  intros W N F. destruct (choice_valid (draws s 0) N F) as [v [E V]].
  unfold sample. rewrite E. split; assumption.
Qed.
Lemma odds_sound K s t : holds K s -> Chance.total t ->
  safe (post K ratios) (exactChance s t).
Proof.
  intros W H. apply Chance.exact_paths in H. destruct H as [[i j] E].
  unfold exactChance, Chance.odds. rewrite E. split; [eexists; reflexivity|exact W].
Qed.


Definition deliver a p s : answer :=
  if before (now s) (expiry (rights p)) then
    match a with
    | Transfer => ret p s
    | Observe =>
      match charge (owed p) (budget s) with
      | None => fail PermissionDenied
      | Some b => ret (settled p) (paid s b)
      end
    end
  else fail DeadlineReached.
Lemma deliver_safe K A p s a : post K A (p,s) -> safe (post K A) (deliver a p s).
Proof.
  intros [H W]. unfold deliver. destruct (before _ _); [|exact Logic.I].
  destruct a; [destruct (charge _ _); [split; assumption|exact Logic.I]|split; assumption].
Qed.
Lemma deliver_exact s p v t :
  deliver Observe p s = ok (v,t) ->
  owed v = [] /\ forall i, (In i (owed p) -> budget s i = S (budget t i)) /\
    (~ In i (owed p) -> budget s i = budget t i).
Proof.
  unfold deliver. destruct (before _ _); try discriminate.
  destruct (charge _ _) eqn:C; try discriminate. intro R. inversion R; subst.
  split; [reflexivity|]. eapply charge_exact; eauto.
Qed.
