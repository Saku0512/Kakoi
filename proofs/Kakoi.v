(* Kakoi Draft 0.1. Safety of the explicitly elaborated calculus.
   See docs/type-safety.md for the interpretation and the precise scope. *)
From Coq Require Import List ZArith Lia.
Import ListNotations.
Set Implicit Arguments.

(* Payloads are untyped. Outer names are static. Arrays retain a component stamp.
   A domain may describe a shape, a refinement, or an intermediate flow fact. *)
Inductive value :=
| I (z : Z) | B (b : bool) | Rat (num den : Z) | F64 (bits : nat)
| Char (c : nat) | Text (cs : list nat) | Variant (enum tag : nat)
| Arr (component : option nat) (xs : list value) | Rec (fields : list (nat * value))
| Tagged (tag : nat) (payload : Z).

Definition domain := value -> Prop.
Definition integer : domain := fun v => exists z, v = I z.
Definition boolean : domain := fun v => exists b, v = B b.
Definition rational : domain := fun v =>
  exists n d, v = Rat n d /\ (0 < d)%Z /\ Z.gcd n d = 1%Z.
Definition scalar (c : nat) := (Z.of_nat c <= 1114111 /\ (Z.of_nat c < 55296 \/ 57343 < Z.of_nat c))%Z.
Definition stringPayload : domain := fun v =>
  exists cs, v = Text cs /\ Forall scalar cs.
Definition arrayOf (ne : option nat) (A : domain) : domain := fun v =>
  exists xs, v = Arr ne xs /\ Forall A xs.
Definition recordOf (fs : list (nat * domain)) : domain := fun v =>
  exists xs, v = Rec xs /\
    Forall2 (fun f x => fst f = fst x /\ snd f (snd x)) fs xs.
Definition name := option nat.
Definition compatible (src dst : name) := src = None \/ src = dst.
Definition combines (l r n : name) :=
  (l = None /\ n = r) \/ (r = None /\ n = l) \/ (l = r /\ n = l).

Record decl := D {
  label : name ;
  shape : domain ;
  (* None denotes a failed check, distinct from a negative result. *)
  accepts : value -> option bool ;
  mutable : bool
}.
Definition valid (d : decl) : domain :=
  fun v => shape d v /\ accepts d v = Some true.

(* An undefined reduction is different from a checked failure. *)
Inductive fault := ZeroDivisor | BadIndex | PredicateFailed | CorrectionFailed
                 | PermissionDenied | DeadlineReached.
Inductive result (A : Type) := ok (x : A) | fail (f : fault) | stuck.
Arguments ok {A} _.
Arguments fail {A} _.
Arguments stuck {A}.
Definition bind {A C} (a : result A) (k : A -> result C) :=
  match a with ok x => k x | fail f => fail f | stuck => stuck end.
Definition safe {A} (P : A -> Prop) (r : result A) :=
  match r with ok x => P x | fail _ => True | stuck => False end.
Lemma bind_safe {A C} (P : A -> Prop) (Q : C -> Prop)
    (r : result A) (k : A -> result C) :
  safe P r -> (forall v, P v -> safe Q (k v)) -> safe Q (bind r k).
Proof. destruct r; simpl; auto. Qed.

Inductive policy := Strict | Repair (act : value -> option value).
(* A failed strict write would be stuck. It is not a runtime escape hatch. *)
Definition finish d p v : result value :=
  match accepts d v with
  | None => fail PredicateFailed
  | Some true => ok v
  | Some false =>
    match p with
    | Strict => stuck
    | Repair act =>
      match act v with
      | None => fail CorrectionFailed
      | Some w =>
        match accepts d w with
        | Some true => ok w
        | Some false => fail CorrectionFailed
        | None => fail PredicateFailed
        end
      end
    end
  end.

Definition admissible (d : decl) (p : policy) (A : domain) :=
  (forall v, A v -> shape d v) /\
  match p with
  | Strict => forall v, A v -> accepts d v = Some true
  | Repair act => forall v w, A v -> accepts d v = Some false ->
                             act v = Some w -> shape d w
  end.
Theorem finish_safe d p A v :
  admissible d p A -> A v -> safe (valid d) (finish d p v).
Proof.
  intros [S H] V. unfold finish. destruct (accepts d v) as [[]|] eqn:E.
  - split; auto.
  - destruct p as [|act]; simpl in H.
    + rewrite (H v V) in E. discriminate.
    + destruct (act v) as [w|] eqn:W; [|exact Logic.I].
      destruct (accepts d w) as [[]|] eqn:F; simpl; auto.
      split; eauto.
  - exact Logic.I.
Qed.

(* A fixed layout models a set of addresses. The status map tracks ownership
   of slots independently of the predicates on their contents. *)
Inductive status := Empty | Live | Moved | Dead | Expired.
Inductive cell := vacant | full (v : value) | moved | dead | expired (v : value).
Definition env := nat -> decl.
Definition context := nat -> status.
Definition store := nat -> cell.
Definition update {A} (s : nat -> A) x v :=
  fun y => if Nat.eq_dec y x then v else s y.
Definition conforms (d : decl) k c :=
  match k, c with
  | Empty, vacant | Moved, moved | Dead, dead => True
  | Live, full v | Expired, expired v => valid d v
  | _, _ => False
  end.
Definition models (G : env) (K : context) (s : store) :=
  forall x, conforms (G x) (K x) (s x).
Lemma store_update G K s x k c :
  models G K s -> conforms (G x) k c ->
  models G (update K x k) (update s x c).
Proof.
  unfold models, update. intros W H y. destruct (Nat.eq_dec y x); subst; auto.
Qed.
Lemma live_lookup G K s x :
  models G K s -> K x = Live -> exists v, s x = full v /\ valid (G x) v.
Proof.
  intros W L. specialize (W x). rewrite L in W.
  destruct (s x); simpl in W; try contradiction. eauto.
Qed.


Inductive arith := Add | Sub | Mul | Div | Rem.
Definition calc op x y : result value :=
  match x,y with
  | I a, I b =>
    match op with
    | Add => ok (I (a + b)) | Sub => ok (I (a - b)) | Mul => ok (I (a * b))
    | Div => if Z.eqb b 0 then fail ZeroDivisor else ok (I (Z.quot a b))
    | Rem => if Z.eqb b 0 then fail ZeroDivisor else ok (I (Z.rem a b))
    end
  | _,_ => stuck
  end.
Lemma calc_safe op x y : integer x -> integer y -> safe integer (calc op x y).
Proof.
  intros [a ->] [b ->]. destruct op; simpl; try destruct (Z.eqb b 0);
    unfold safe, integer; eauto.
Qed.

Definition select x i : result value :=
  match x,i with
  | Arr _ xs, I n =>
    if Z.ltb n 0 then fail BadIndex else
      match nth_error xs (Z.to_nat n) with
      | Some v => ok v | None => fail BadIndex end
  | _,_ => stuck
  end.
Lemma select_safe ne A x i :
  arrayOf ne A x -> integer i -> safe A (select x i).
Proof.
  intros [xs [-> H]] [n ->]. simpl. destruct (Z.ltb n 0); [exact Logic.I|].
  destruct (nth_error xs (Z.to_nat n)) eqn:E; [|exact Logic.I].
  rewrite Forall_forall in H. apply H. eapply nth_error_In; eauto.
Qed.

Definition prepend ne v a : result value :=
  match a with Arr _ xs => ok (Arr ne (v :: xs)) | _ => stuck end.
Lemma prepend_safe ne (A : domain) v a :
  A v -> arrayOf ne A a -> safe (arrayOf ne A) (prepend ne v a).
Proof.
  intros H [xs [-> X]]. exists (v::xs). split; [reflexivity|constructor; auto].
Qed.

Definition image (op : arith) (A D : domain) : domain :=
  fun z => exists x y, A x /\ D y /\ calc op x y = ok z.

Inductive expr :=
| Lit (v : value) | Get (x : nat)
| Bin (op : arith) (l r : expr)
| And (l r : expr)
| At (a i : expr)
| Base (e : expr)
| InType (d : decl) (e : expr)
| Cast (d : decl) (p : policy) (e : expr)
| IfE (guard l r : expr)
| EmptyArray (ne : name)
| Prepend (ne : name) (head tail : expr).
Definition test (d : decl) v : result value :=
  match accepts d v with
  | Some b => ok (B b) | None => fail PredicateFailed
  end.
Fixpoint eval (s : store) e : result value :=
  match e with
  | EmptyArray ne => ok (Arr ne [])
  | Prepend ne h t => bind (eval s h) (fun v => bind (eval s t) (prepend ne v))
  | Lit v => ok v
  | Get x => match s x with full v => ok v | _ => stuck end
  | Bin op l r => bind (eval s l) (fun x => bind (eval s r) (calc op x))
  | And l r => bind (eval s l) (fun v =>
      match v with B true => eval s r | B false => ok (B false) | _ => stuck end)
  | At a i => bind (eval s a) (fun x => bind (eval s i) (select x))
  | Base e' => eval s e'
  | InType d e' => bind (eval s e') (test d)
  | Cast d p e' => bind (eval s e') (finish d p)
  | IfE g l r => bind (eval s g) (fun v =>
      match v with B b => if b then eval s l else eval s r | _ => stuck end)
  end.

(* A is a possible-result predicate, not the domain of the carried name.
   There is no rule changing a name by weakening. *)
Inductive typing (G : env) (K : context) : expr -> name -> domain -> Prop :=
| TyInt z : typing G K (Lit (I z)) None (fun w => w = I z)
| TyBool b : typing G K (Lit (B b)) None (fun w => w = B b)
| TyText cs : Forall scalar cs ->
    typing G K (Lit (Text cs)) None (fun w => w = Text cs)
| TyEmptyArray ne A : typing G K (EmptyArray ne) None (arrayOf ne A)
| TyPrepend ne h t A : typing G K h ne A -> typing G K t None (arrayOf ne A) ->
    typing G K (Prepend ne h t) None (arrayOf ne A)
| TyGet x : K x = Live ->
    typing G K (Get x) (label (G x)) (valid (G x))
| TyBin op l r nl nr n : typing G K l nl integer -> typing G K r nr integer ->
    combines nl nr n -> typing G K (Bin op l r) n integer
| TyImage op l r nl nr n A D : typing G K l nl A -> typing G K r nr D ->
    (forall x, A x -> integer x) -> (forall y, D y -> integer y) ->
    combines nl nr n -> typing G K (Bin op l r) n (image op A D)
| TyAnd l r nl nr n : typing G K l nl boolean -> typing G K r nr boolean ->
    combines nl nr n -> typing G K (And l r) n boolean
| TyAt a i na ne A : typing G K a na (arrayOf ne A) ->
    typing G K i None integer ->
    typing G K (At a i) ne A
| TyBase e n A : typing G K e n A -> typing G K (Base e) None A
| TyTest d e n A : typing G K e n A ->
    (forall v, A v -> shape d v) -> typing G K (InType d e) None boolean
| TyCast d p e n A : typing G K e n A -> compatible n (label d) ->
    admissible d p A -> typing G K (Cast d p e) (label d) (valid d)
| TyIf g l r ng n A : typing G K g ng boolean ->
    typing G K l n A -> typing G K r n A -> typing G K (IfE g l r) n A
| TyWeaken e n A (P : domain) : typing G K e n A ->
    (forall v, A v -> P v) -> typing G K e n P.

Theorem expression_safety G K e n A :
  typing G K e n A -> forall s, models G K s -> safe A (eval s e).
Proof.
  induction 1; intros s W; simpl.
  - reflexivity.
  - reflexivity.
  - reflexivity.
  - exists []. split; constructor.
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros x X.
    eapply bind_safe; [apply IHtyping2; assumption|]. intros y Y.
    apply prepend_safe; assumption.
  - destruct (live_lookup x W H) as [v [E V]]. rewrite E. exact V.
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros x X.
    eapply bind_safe; [apply IHtyping2; assumption|]. intros y Y. exact (calc_safe op X Y).
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros x X.
    eapply bind_safe; [apply IHtyping2; assumption|]. intros y Y.
    pose proof (calc_safe op (H1 x X) (H2 y Y)) as S.
    destruct (calc op x y) eqn:E; simpl in *; auto.
    exists x,y. auto.
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros v [b ->].
    destruct b; [apply IHtyping2; assumption|]. exists false. reflexivity.
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros x X.
    eapply bind_safe; [apply IHtyping2; assumption|]. intros y Y. eapply select_safe; eauto.
  - auto.
  - eapply bind_safe; [apply IHtyping; assumption|]. intros v V.
    unfold test. destruct (accepts d v); simpl; unfold boolean; eauto.
  - eapply bind_safe; [apply IHtyping; assumption|].
    intros v V. eapply finish_safe; eauto.
  - eapply bind_safe; [apply IHtyping1; assumption|]. intros v [b ->].
    destruct b; auto.
  - specialize (IHtyping s W). destruct (eval s e); simpl in *; auto.
Qed.


(* Guards justify a strict destination only for the very same payload. *)
Theorem guarded_strict d v :
  shape d v -> test d v = ok (B true) -> finish d Strict v = ok v /\ valid d v.
Proof.
  intros Sh. unfold test, finish, valid. destruct (accepts d v) as [[]|];
    intro E; try discriminate; auto.
Qed.
Theorem no_silent_retag a b :
  compatible (Some a) (Some b) -> a = b.
Proof. intros [E|E]; congruence. Qed.
Theorem no_mixed_arithmetic a b n :
  combines (Some a) (Some b) n -> a = b.
Proof. unfold combines. intros [[E _]|[[E _]|[E _]]]; congruence. Qed.

(* Counter identity is independent of the address carrying it. *)
Definition bank := nat -> nat.
Definition debit (need : list nat) (b : bank) : bank :=
  fun i => if in_dec Nat.eq_dec i need then Nat.pred (b i) else b i.
Definition affordable (need : list nat) (b : bank) :=
  forallb (fun i => 0 <? b i) need.
Definition charge need b :=
  if affordable need b then Some (debit need b) else None.
Lemma charge_exact need b b' :
  charge need b = Some b' -> forall i,
    (In i need -> b i = S (b' i)) /\ (~ In i need -> b i = b' i).
Proof.
  unfold charge. destruct (affordable need b) eqn:E; [|discriminate].
  intro H. inversion H; subst. intros i. unfold debit.
  destruct (in_dec Nat.eq_dec i need) as [P|P].
  - unfold affordable in E. rewrite forallb_forall in E.
    specialize (E i P). apply Nat.ltb_lt in E. split; intros; [lia|contradiction].
  - split; intros; auto; contradiction.
Qed.
Lemma charge_denied need b i :
  In i need -> b i = 0 -> charge need b = None.
Proof.
  intros M Z. destruct (charge need b) eqn:E; auto.
  destruct (charge_exact _ _ E i) as [P _]. specialize (P M). lia.
Qed.

(* Commands act on resolved addresses. A transfer is an elaborated move,
   not an implicit move for every Get. Guard requests a single atomic debit. *)
Inductive code :=
| Halt | Jump (pc : nat)
| Branch (e : expr) (yes no : code)
| Write (x : nat) (p : policy) (e : expr) (tail : code)
| Move (x y : nat) (tail : code)
| Kill (x : nat) (tail : code)
| Expire (x : nat) (tail : code)
| Guard (need : list nat) (deadline : option nat) (tail : code).

Definition writable k d :=
  k = Empty \/ ((k = Moved \/ k = Live) /\ mutable d = true).
Definition initializing k d := k = Empty \/ (k = Moved /\ mutable d = true).
Definition blocks := nat -> code.
Definition signatures := nat -> context.

Inductive checks (G : env) (L : signatures) : context -> code -> Prop :=
| CHalt K : checks G L K Halt
| CJump pc : checks G L (L pc) (Jump pc)
| CBranch K e n a b :
    typing G K e n boolean ->
    checks G L K a -> checks G L K b -> checks G L K (Branch e a b)
| CWrite K x p e t :
    writable (K x) (G x) ->
    typing G K (Cast (G x) p e) (label (G x)) (valid (G x)) ->
    checks G L (update K x Live) t ->
    checks G L K (Write x p e t)
| CMove K x y t :
    K x = Live -> initializing (K y) (G y) -> x <> y ->
    label (G x) = label (G y) ->
    (forall v, valid (G x) v -> valid (G y) v) ->
    checks G L (update (update K x Moved) y Live) t ->
    checks G L K (Move x y t)
| CKill K x t :
    K x = Live -> mutable (G x) = true ->
    checks G L (update K x Dead) t -> checks G L K (Kill x t)
| CExpire K x t :
    K x = Live -> checks G L (update K x Expired) t ->
    checks G L K (Expire x t)
| CGuard K need deadline t :
    checks G L K t -> checks G L K (Guard need deadline t).

Definition linked G L (P : blocks) := forall pc, checks G L (L pc) (P pc).
Record config := cfg { mem : store ; credits : bank ; control : code }.
Definition before (now : nat) (deadline : option nat) :=
  match deadline with Some t => now <? t | None => true end.

(* None at the outer layer means normal termination.
   Some stuck would be a type/state error, not a checked failure. *)
Definition next (G : env) (P : blocks) (now : nat) (q : config) : option (result config) :=
  let '(cfg s b c) := q in
  match c with
  | Halt => None
  | Jump pc => Some (ok (cfg s b (P pc)))
  | Branch e a d => Some (bind (eval s e) (fun v =>
      match v with B z => ok (cfg s b (if z then a else d)) | _ => stuck end))
  | Write x p e t => Some (bind (eval s (Cast (G x) p e)) (fun w =>
        ok (cfg (update s x (full w)) b t)))
  | Move x y t => Some (
      match s x, s y with
      | full v, vacant | full v, moved =>
          ok (cfg (update (update s x moved) y (full v)) b t)
      | _,_ => stuck end)
  | Kill x t => Some (match s x with
      | full _ => ok (cfg (update s x dead) b t) | _ => stuck end)
  | Expire x t => Some (match s x with
      | full v => ok (cfg (update s x (expired v)) b t) | _ => stuck end)
  | Guard need dl t => Some (
      if before now dl then
        match charge need b with
        | Some b' => ok (cfg s b' t)
        | None => fail PermissionDenied end
      else fail DeadlineReached)
  end.


Definition wf G L q :=
  exists K, models G K (mem q) /\ checks G L K (control q).
Definition dominates (b b' : bank) := forall i, b' i <= b i.
Definition post G L b q := wf G L q /\ dominates b (credits q).
Lemma unchanged G L K s b c :
  models G K s -> checks G L K c -> post G L b (cfg s b c).
Proof.
  intros. split; [exists K; simpl; auto | intro; apply Nat.le_refl].
Qed.
Lemma charge_le need b b' : charge need b = Some b' -> dominates b b'.
Proof.
  unfold charge. destruct (affordable need b); [|discriminate].
  intro E. inversion E; subst. intro i. unfold debit.
  destruct (in_dec Nat.eq_dec i need); lia.
Qed.
Theorem step_safety G L P now q :
  linked G L P -> wf G L q ->
  match next G P now q with
  | None => control q = Halt
  | Some r => safe (post G L (credits q)) r
  end.
Proof.
  destruct q as [s b c]. intros Link [K [W C]]. cbn in W,C.
  destruct C.
  - reflexivity.
  - eapply unchanged; eauto.
  - change (safe (post G L b)
      (bind (eval s e) (fun v => match v with
      | B z => ok (cfg s b (if z then a else b0)) | _ => stuck end))).
    eapply bind_safe; [eapply expression_safety; eauto |].
    intros v [z ->]. destruct z; eapply unchanged; eauto.
  - change (safe (post G L b) (bind (eval s (Cast (G x) p e))
      (fun w => ok (cfg (update s x (full w)) b t)))).
    eapply bind_safe; [eapply expression_safety; eauto |].
    intros v V. eapply unchanged; [|exact C]. eapply store_update; [exact W|exact V].
  - destruct (live_lookup x W H) as [v [E V]].
    assert (Y : s y = vacant \/ s y = moved).
    { specialize (W y). destruct H0 as [D|[D _]]; rewrite D in W;
        destruct (s y); simpl in W; tauto. }
    assert (U : models G (update (update K x Moved) y Live)
                          (update (update s x moved) y (full v))).
    { apply store_update; [apply store_update; [exact W|exact Logic.I]|].
      apply H3. exact V. }
    cbn. rewrite E. destruct Y as [Y|Y]; rewrite Y; eapply unchanged; eauto.
  - destruct (live_lookup x W H) as [v [E V]]. cbn. rewrite E.
    eapply unchanged; [|exact C]. eapply store_update; [exact W|exact Logic.I].
  - destruct (live_lookup x W H) as [v [E V]]. cbn. rewrite E.
    eapply unchanged; [|exact C]. eapply store_update; [exact W|exact V].
  - cbn. destruct (before now deadline); [|exact Logic.I].
    destruct (charge need b) as [b'|] eqn:E; [|exact Logic.I].
    split; [exists K; simpl; auto | eapply charge_le; exact E].
Qed.


Theorem progress G L P now q :
  linked G L P -> wf G L q ->
  (control q = Halt /\ next G P now q = None) \/
  (exists f, next G P now q = Some (fail f)) \/
  (exists q', next G P now q = Some (ok q')).
Proof.
  intros H W. pose proof (step_safety now H W) as S.
  destruct (next G P now q) as [[r|f|]|]; simpl in S; eauto; contradiction.
Qed.

Theorem preservation G L P now q q' :
  linked G L P -> wf G L q -> next G P now q = Some (ok q') ->
  wf G L q' /\ dominates (credits q) (credits q').
Proof.
  intros H W E. pose proof (step_safety now H W) as S.
  rewrite E in S. exact S.
Qed.

Inductive reaches G P (start : config) : config -> Prop :=
| Here : reaches G P start start
| More q q' now : reaches G P start q ->
    next G P now q = Some (ok q') -> reaches G P start q'.

Theorem reachable_invariant G L P start q :
  linked G L P -> wf G L start -> reaches G P start q ->
  wf G L q /\ dominates (credits start) (credits q).
Proof.
  intros H W R. induction R.
  - split; [assumption|intro; apply Nat.le_refl].
  - destruct IHR as [T B].
    destruct (preservation now H T H0) as [U D].
    split; [exact U|]. intro i. eapply Nat.le_trans; [apply D|apply B].
Qed.

Definition stored (c : cell) v := c = full v \/ c = expired v.
Lemma stored_valid G L q x v : wf G L q ->
  stored (mem q x) v -> valid (G x) v.
Proof.
  intros [K [W _]] H. specialize (W x).
  destruct H as [E|E]; rewrite E in W; destruct (K x); simpl in W; tauto.
Qed.
Theorem type_safety G L P start q :
  linked G L P -> wf G L start -> reaches G P start q ->
  (forall now, next G P now q <> Some stuck) /\
  (forall x v, stored (mem q x) v -> valid (G x) v) /\
  dominates (credits start) (credits q).
Proof.
  intros H W R. destruct (reachable_invariant H W R) as [T D].
  split.
  - intros now E. pose proof (step_safety now H T) as S.
    rewrite E in S. exact S.
  - split; [intros; eapply stored_valid; eauto|exact D].
Qed.

Definition initial (b : bank) (c : code) := cfg (fun _ => vacant) b c.
Corollary from_empty G L P c b q :
  linked G L P -> checks G L (fun _ => Empty) c ->
  reaches G P (initial b c) q ->
  (forall now, next G P now q <> Some stuck) /\
  (forall x v, stored (mem q x) v -> valid (G x) v) /\
  dominates b (credits q).
Proof.
  intros H C R. eapply (@type_safety G L P (initial b c) q); [exact H| |exact R].
  exists (fun _ => Empty). split; [intro; exact Logic.I|exact C].
Qed.


(* Non-vacuity and stronger totality results for the integer policies. *)
Module Intervals.
Open Scope Z_scope.
Definition within lo hi x := lo <= x <= hi.
Definition interval (n : name) lo hi :=
  D n integer (fun v => match v with
    | I z => Some ((lo <=? z) && (z <=? hi))%bool
    | _ => None end) true.
Definition wrap lo hi x := lo + (x - lo) mod (hi - lo + 1).
Definition clamp lo hi x := Z.max lo (Z.min hi x).
Definition bounce lo hi x :=
  let d := hi - lo in
  if d =? 0 then lo else
  let r := (x - lo) mod (2*d) in lo + Z.min r (2*d - r).
Lemma wrap_range lo hi x : lo <= hi -> within lo hi (wrap lo hi x).
Proof.
  intros. unfold within, wrap.
  pose proof (Z.mod_pos_bound (x-lo) (hi-lo+1) ltac:(lia)). lia.
Qed.
Lemma clamp_range lo hi x : lo <= hi -> within lo hi (clamp lo hi x).
Proof. unfold within, clamp. lia. Qed.
Lemma bounce_range lo hi x : lo <= hi -> within lo hi (bounce lo hi x).
Proof.
  intro H. unfold within, bounce. destruct (hi - lo =? 0) eqn:E.
  - apply Z.eqb_eq in E. lia.
  - apply Z.eqb_neq in E.
    pose proof (Z.mod_pos_bound (x-lo) (2*(hi-lo)) ltac:(lia)). lia.
Qed.
Lemma valid_interval n lo hi x :
  valid (interval n lo hi) (I x) <-> within lo hi x.
Proof.
  unfold valid, interval, within. simpl. split.
  - intros [_ E]. injection E as E. rewrite Bool.andb_true_iff, !Z.leb_le in E. exact E.
  - intro H. split; [exists x; reflexivity|]. f_equal.
    rewrite Bool.andb_true_iff, !Z.leb_le. exact H.
Qed.
Definition correct (f : Z -> Z) :=
  Repair (fun v => match v with I x => Some (I (f x)) | _ => None end).
Lemma correction_admissible n lo hi f :
  admissible (interval n lo hi) (correct f) integer.
Proof.
  split; [auto|]. intros x w [i ->] _ E. inversion E. exists (f i). reflexivity.
Qed.
Lemma repair_total n lo hi f :
  (forall x, within lo hi (f x)) -> forall x,
  exists z, finish (interval n lo hi) (correct f) (I x) = ok (I z) /\
    within lo hi z.
Proof.
  intros F x. unfold finish, correct.
  destruct (accepts (interval n lo hi) (I x)) as [b|] eqn:E.
  - destruct b.
    + exists x. split; [reflexivity|]. apply (valid_interval n).
      split; [exists x; reflexivity|assumption].
    + exists (f x). split; [|apply F].
      destruct (proj2 (valid_interval n lo hi (f x)) (F x)) as [_ V].
      rewrite V. reflexivity.
  - discriminate.
Qed.
Theorem builtins_total n lo hi x f : lo <= hi ->
  (f = wrap lo hi \/ f = clamp lo hi \/ f = bounce lo hi \/
    exists c, within lo hi c /\ f = (fun _ => c)) ->
  exists z, finish (interval n lo hi) (correct f) (I x) = ok (I z) /\
    within lo hi z.
Proof.
  intros H P. apply repair_total. intro y.
  destruct P as [->|[->|[->|[c [C ->]]]]]; auto using wrap_range, clamp_range, bounce_range.
Qed.

Definition range lo hi : domain := fun v =>
  exists z, v = I z /\ within lo hi z.
Lemma plus_image a b c d v :
  image Add (range a b) (range c d) v -> range (a+c) (b+d) v.
Proof.
  intros [x [y [[i [-> H]] [[j [-> K]] E]]]].
  inversion E. exists (i+j). unfold within in *. split; [reflexivity|lia].
Qed.
Lemma strict_range n lo hi a b : lo <= a -> b <= hi ->
  admissible (interval n lo hi) Strict (range a b).
Proof.
  intros L U. split; intros v [x [-> X]].
  - exists x. reflexivity.
  - apply (proj2 (valid_interval n lo hi x)). unfold within in *. lia.
Qed.

Definition hour := interval (Some 1%nat) 0 23.
Definition rollover := correct (wrap 0 23).
Definition addOne := Bin Add (Get 0%nat) (Lit (I 1)).
Definition clock :=
  Write 0%nat Strict (Lit (I 23)) (Write 0%nat rollover addOne Halt).
Definition hours : env := fun _ => hour.
Example clock_typed L : checks hours L (fun _ => Empty) clock.
Proof.
  apply CWrite.
  - left. reflexivity.
  - eapply TyCast; [apply TyInt|left; reflexivity|].
    split; intros v ->; [exists 23|]; reflexivity.
  - apply CWrite.
    + right. split; [right|]; reflexivity.
    + eapply TyCast with (n := Some 1%nat) (A := integer).
      * eapply TyBin.
        -- eapply TyWeaken; [apply TyGet; reflexivity|]. intros v [V _]. exact V.
        -- eapply TyWeaken; [apply TyInt|]. intros v ->. exists 1. reflexivity.
        -- right. left. split; reflexivity.
      * right. reflexivity.
      * apply correction_admissible.
    + apply CHalt.
Qed.
Example pending_24 :
  eval (update (fun _ => vacant) 0%nat (full (I 23))) addOne = ok (I 24).
Proof. reflexivity. Qed.
Example clock_runs P b now :
  exists q q', next hours P now (initial b clock) = Some (ok q) /\
    next hours P now q = Some (ok q') /\ mem q' 0%nat = full (I 0) /\
    control q' = Halt.
Proof. do 2 eexists. repeat split; reflexivity. Qed.
End Intervals.


(* Concrete protection properties of the machine, independent of expression typing. *)
Lemma move_exclusive G P now s b x y t q :
  x <> y -> next G P now (cfg s b (Move x y t)) = Some (ok q) ->
  exists v, s x = full v /\ mem q x = moved /\ mem q y = full v /\
    eval (mem q) (Get x) = stuck.
Proof.
  intros N. cbn. destruct (s x); try discriminate.
  destruct (s y); try discriminate; intro E; inversion E; subst;
    eexists; cbn; unfold update;
    repeat destruct Nat.eq_dec; try congruence; repeat split; congruence.
Qed.
Lemma guard_success G P now s b ns dl t q :
  next G P now (cfg s b (Guard ns dl t)) = Some (ok q) ->
  before now dl = true /\
  forall i, (In i ns -> b i = S (credits q i)) /\
            (~ In i ns -> b i = credits q i).
Proof.
  cbn. destruct (before now dl); [|discriminate].
  destruct (charge ns b) eqn:E; [|discriminate].
  intro H. inversion H; subst. split; auto. eapply charge_exact; exact E.
Qed.
Example deadline_equality G P s b t ns now :
  next G P now (cfg s b (Guard ns (Some now) t)) = Some (fail DeadlineReached).
Proof. cbn [next before]. rewrite Nat.ltb_irrefl. reflexivity. Qed.
Example unchecked_access G P b now :
  next G P now (initial b (Branch (Get 0) Halt Halt)) = Some stuck.
Proof. reflexivity. Qed.
Example unchecked_strict :
  finish Intervals.hour Strict (I 24) = stuck.
Proof. reflexivity. Qed.
Example bad_repair :
  finish Intervals.hour (Intervals.correct (fun _ => 24%Z)) (I 25)
    = fail CorrectionFailed.
Proof. reflexivity. Qed.
Example masked_read :
  eval (fun _ => moved) (And (Lit (B false)) (Get 0)) = ok (B false).
Proof. reflexivity. Qed.


(* Separate finite family routing lemma. The transition graph may have cycles.
   Only the finally selected member may be committed. *)
Module Families.
Inductive action := Reject | Forward (dst : nat) | Replace (z : Z).
Record family := Family {
  member : nat -> Z -> bool ;
  familyCheck : Z -> bool ;
  route : nat -> Z -> action
}.
Definition belongs f : domain := fun v =>
  exists i z, v = Tagged i z /\ member f i z = true /\ familyCheck f z = true.
Definition commit f i z : result value :=
  if (member f i z && familyCheck f z)%bool
  then ok (Tagged i z) else fail CorrectionFailed.
Definition travel f z i :=
  if member f i z then Replace z else route f i z.
Fixpoint resolve f z i fuel (visited : list nat) : result value :=
  match fuel with
  | 0 => fail CorrectionFailed
  | S n =>
      if in_dec Nat.eq_dec i visited then fail CorrectionFailed else
      match travel f z i with
      | Reject => fail CorrectionFailed
      | Forward j => resolve f z j n (i::visited)
      | Replace w => commit f i w
      end
  end.
Lemma commit_safe f i z : safe (belongs f) (commit f i z).
Proof.
  unfold commit. destruct (member f i z && familyCheck f z)%bool eqn:E.
  - apply Bool.andb_true_iff in E. exists i,z. auto.
  - exact Logic.I.
Qed.
Theorem route_safe f z fuel i visited :
  safe (belongs f) (resolve f z i fuel visited).
Proof.
  revert i visited. induction fuel; intros; simpl; [auto|].
  destruct (in_dec Nat.eq_dec i visited); [exact Logic.I|].
  destruct (travel f z i); [exact Logic.I|apply IHfuel|apply commit_safe].
Qed.
Definition disjoint f := forall i j z,
  member f i z = true -> member f j z = true -> i = j.
Corollary unique_tag f z fuel i visited j w :
  disjoint f -> resolve f z i fuel visited = ok (Tagged j w) ->
  forall k, member f k w = true -> k = j.
Proof.
  intros D E k M. pose proof (route_safe f z fuel i visited) as V.
  rewrite E in V. destruct V as [a [b [F [A _]]]].
  inversion F; subst. eapply D; eauto.
Qed.
End Families.

(* A closed, generic transfer theorem. Its premises are obligations for a
   separate source semantics, not postulates or a certified compiler. *)
Section Transfer.
Context {S : Type} (sourceStep : S -> S -> Prop) (bad : S -> Prop).
Variable G : env.
Variable L : signatures.
Variable P : blocks.
Variable related : S -> config -> Prop.
Inductive sourceReach (s : S) : S -> Prop :=
| SourceHere : sourceReach s s
| SourceMore u v : sourceReach s u -> sourceStep u v -> sourceReach s v.

Lemma compose_steps a b c : reaches G P a b -> reaches G P b c -> reaches G P a c.
Proof.
  intros A B. induction B; [exact A|]. eapply More; eauto.
Qed.
Theorem transfer
    (links : linked G L P)
    (simulate : forall s t q, related s q -> sourceStep s t ->
      exists r, reaches G P q r /\ related t r)
    (reflect_bad : forall s q, related s q -> bad s ->
      exists now, next G P now q = Some stuck)
    s q t :
  related s q -> wf G L q -> sourceReach s t -> ~ bad t.
Proof.
  intros R W T.
  assert (M : exists r, reaches G P q r /\ related t r).
  { induction T.
    - exists q. split; [constructor|assumption].
    - destruct IHT as [p [A B]]. destruct (simulate _ _ _ B H) as [r [U V]].
      exists r. split; [eapply compose_steps; eauto|assumption]. }
  destruct M as [r [A B]]. intro F.
  destruct (reflect_bad _ _ B F) as [now E].
  exact ((proj1 (type_safety links W A)) now E).
Qed.
End Transfer.


(* A terminal slot can never regain its payload in the same allocation. *)
Definition terminal (c : cell) := c = dead \/ exists v, c = expired v.
Lemma terminal_status G K s x :
  models G K s -> terminal (s x) -> K x = Dead \/ K x = Expired.
Proof.
  intros W [D|[v D]]; specialize (W x); rewrite D in W;
    destruct (K x); simpl in W; tauto.
Qed.
Lemma terminal_step G L P now q r x :
  wf G L q -> next G P now q = Some (ok r) ->
  terminal (mem q x) -> mem r x = mem q x.
Proof.
  destruct q as [s b c]. intros [K [W C]]. cbn in W,C. intro E. cbn.
  intro T. pose proof (terminal_status x W T) as X.
  destruct C.
  - discriminate.
  - inversion E. reflexivity.
  - cbn [next] in E. destruct (eval s e) as [v| |]; try discriminate.
    destruct v; inversion E; reflexivity.
  - cbn [next] in E. destruct (eval s (Cast (G x0) p e)); try discriminate.
    inversion E; subst. cbn. unfold update.
    destruct (Nat.eq_dec x x0); [subst; unfold writable in H; intuition congruence|auto].
  - cbn [next] in E. destruct (s x0); try discriminate.
    assert (A : x <> x0) by (intro; subst; intuition congruence).
    assert (D : x <> y) by (intro; subst; unfold initializing in H0; intuition congruence).
    destruct (s y); inversion E; subst; cbn; unfold update;
      repeat destruct Nat.eq_dec; congruence.
  - cbn [next] in E. destruct (s x0); try discriminate. inversion E; subst.
    cbn. unfold update. destruct Nat.eq_dec; [subst; intuition congruence|auto].
  - cbn [next] in E. destruct (s x0); try discriminate. inversion E; subst.
    cbn. unfold update. destruct Nat.eq_dec; [subst; intuition congruence|auto].
  - cbn [next] in E. destruct (before now deadline); try discriminate.
    destruct (charge need b); inversion E; reflexivity.
Qed.
Theorem no_revival G L P q r x :
  linked G L P -> wf G L q -> reaches G P q r ->
  terminal (mem q x) -> mem r x = mem q x.
Proof.
  intros H W R T. induction R; [reflexivity|].
  pose proof (proj1 (reachable_invariant H W R)) as U.
  rewrite (@terminal_step G L P now q0 q' x U H0); [assumption|rewrite IHR; assumption].
Qed.


(* A trace counts guard occurrences, not list entries. This handles shared
   identities inside an occurrence without merging distinct reads. *)
Definition requested (c : code) i :=
  match c with
  | Guard ns _ _ => if in_dec Nat.eq_dec i ns then 1 else 0
  | _ => 0
  end.
Lemma one_debit G P now q r i :
  next G P now q = Some (ok r) ->
  credits q i = requested (control q) i + credits r i.
Proof.
  destruct q as [s b c]. destruct c; cbn [next]; intro E; try discriminate.
  - inversion E. reflexivity.
  - destruct (eval s e) as [v| |]; try discriminate. destruct v; inversion E; reflexivity.
  - destruct (eval s (Cast (G x) p e)); inversion E; reflexivity.
  - destruct (s x), (s y); inversion E; reflexivity.
  - destruct (s x); inversion E; reflexivity.
  - destruct (s x); inversion E; reflexivity.
  - pose proof (@guard_success G P now s b need deadline c r E) as [_ D].
    specialize (D i). cbn [credits control requested].
    destruct (in_dec Nat.eq_dec i need); [apply (proj1 D)|apply (proj2 D)]; auto.
Qed.
Inductive trace G P (q : config) : list code -> config -> Prop :=
| TraceStart : trace G P q [] q
| TraceNext history r t now : trace G P q history r ->
    next G P now r = Some (ok t) -> trace G P q (control r :: history) t.
Definition spent history i :=
  fold_right (fun c n => requested c i + n) 0 history.
Theorem conservation G P q history t i :
  trace G P q history t ->
  credits q i = spent history i + credits t i.
Proof.
  intro R. induction R; [reflexivity|].
  pose proof (@one_debit G P now r t i H). cbn [spent fold_right].
  unfold spent in IHR. lia.
Qed.
Corollary no_overdraft G P q history t i :
  trace G P q history t -> spent history i <= credits q i.
Proof. intro T. rewrite (conservation i T). lia. Qed.


(* A direct source-fragment theorem with an executable, syntax-directed
   checker. The environment contains resolved initialized integer variables. *)
Module Source.
Import Intervals.
Open Scope Z_scope.
Inductive mode := Require | Wrap | Clamp | Bounce | Respawn (k : Z).
Record slot := Slot {
  identity : name ; low : Z ; high : Z ; modeOf : mode ; canWrite : bool
}.
Definition layout := nat -> slot.
Definition memory := nat -> Z.
Definition legal d :=
  low d <= high d /\
  match modeOf d with Respawn k => within (low d) (high d) k | _ => True end.
Definition organized (g : layout) :=
  (forall x, legal (g x)) /\
  (forall x y n, identity (g x) = Some n -> identity (g y) = Some n ->
     low (g x) = low (g y) /\ high (g x) = high (g y) /\
     modeOf (g x) = modeOf (g y)).
Definition invariant (g : layout) (m : memory) :=
  forall x, within (low (g x)) (high (g x)) (m x).

Inductive term :=
| Num (z : Z) | Var (x : nat) | Strip (e : term)
| Plus (l r : term) | Minus (l r : term) | Neg (e : term).
Fixpoint valueOf (m : memory) e :=
  match e with
  | Num n => n | Var x => m x | Strip a => valueOf m a
  | Plus a b => valueOf m a + valueOf m b
  | Minus a b => valueOf m a - valueOf m b
  | Neg a => - valueOf m a
  end.

Record bounds := Bounds { tag : name ; lower : Z ; upper : Z }.
Definition join (a b : name) : option name :=
  match a,b with
  | None,n | n,None => Some n
  | Some i,Some j => if Nat.eq_dec i j then Some a else None
  end.
Lemma join_sound a b n : join a b = Some n -> combines a b n.
Proof.
  unfold combines. destruct a,b; cbn; try destruct Nat.eq_dec;
    intro E; inversion E; subst; eauto.
Qed.
Definition combine (sub : bool) (a b : option bounds) :=
  match a,b with
  | Some x, Some y =>
    match join (tag x) (tag y) with
    | None => None
    | Some n =>
      if sub then Some (Bounds n (lower x - upper y) (upper x - lower y))
      else Some (Bounds n (lower x + lower y) (upper x + upper y))
    end
  | _,_ => None
  end.
Fixpoint infer (g : layout) e : option bounds :=
  match e with
  | Num z => Some (Bounds None z z)
  | Var x => Some (Bounds (identity (g x)) (low (g x)) (high (g x)))
  | Strip a => option_map (fun t => Bounds None (lower t) (upper t)) (infer g a)
  | Plus a b => combine false (infer g a) (infer g b)
  | Minus a b => combine true (infer g a) (infer g b)
  | Neg a => option_map (fun t => Bounds (tag t) (-upper t) (-lower t)) (infer g a)
  end.

Theorem inference_sound g m e : invariant g m -> forall t, infer g e = Some t ->
  within (lower t) (upper t) (valueOf m e).
Proof.
  intro W. induction e; cbn; intros t T.
  - inversion T; subst; cbn. unfold within. lia.
  - inversion T; subst. apply W.
  - destruct (infer g e) as [a|]; inversion T; subst. exact (IHe a eq_refl).
  - destruct (infer g e1) as [a|], (infer g e2) as [b|]; cbn in T; try discriminate.
    destruct (join (tag a) (tag b)); inversion T; subst; cbn.
    specialize (IHe1 a eq_refl). specialize (IHe2 b eq_refl). unfold within in *. lia.
  - destruct (infer g e1) as [a|], (infer g e2) as [b|]; cbn in T; try discriminate.
    destruct (join (tag a) (tag b)); inversion T; subst; cbn.
    specialize (IHe1 a eq_refl). specialize (IHe2 b eq_refl). unfold within in *. lia.
  - destruct (infer g e) as [a|]; inversion T; subst; cbn.
    specialize (IHe a eq_refl). unfold within in *. lia.
Qed.

Definition namesOK (a b : name) :=
  match a,b with
  | None,_ => true
  | Some x,Some y => Nat.eqb x y
  | _,_ => false
  end.
Lemma names_sound a b : namesOK a b = true -> compatible a b.
Proof.
  destruct a,b; cbn; unfold compatible; try tauto; try discriminate.
  intro E. apply Nat.eqb_eq in E. subst. auto.
Qed.
Definition acceptsBounds (d : slot) (t : bounds) :=
  (canWrite d && namesOK (tag t) (identity d) &&
   match modeOf d with
   | Require => (low d <=? lower t) && (upper t <=? high d)
   | _ => true
   end)%bool.
Definition assignment := (nat * term)%type.
Definition checkOne (g : layout) (u : assignment) :=
  match infer g (snd u) with
  | Some t => acceptsBounds (g (fst u)) t
  | None => false
  end.
Definition check g := forallb (checkOne g).

(* Evaluation never calls infer or check. None denotes a strict violation. *)
Definition adjust (d : slot) z :=
  if ((low d <=? z) && (z <=? high d))%bool then Some z else
  match modeOf d with
  | Require => None
  | Wrap => Some (wrap (low d) (high d) z)
  | Clamp => Some (clamp (low d) (high d) z)
  | Bounce => Some (bounce (low d) (high d) z)
  | Respawn k => Some k
  end.
Definition execute (g : layout) (m : memory) (u : assignment) :=
  match adjust (g (fst u)) (valueOf m (snd u)) with
  | Some v => Some (update m (fst u) v)
  | None => None
  end.
Fixpoint run g m (us : list assignment) :=
  match us with
  | [] => Some m
  | u :: rest =>
      match execute g m u with
      | Some m' => run g m' rest
      | None => None
      end
  end.
Lemma adjust_sound d t z :
  legal d -> acceptsBounds d t = true -> within (lower t) (upper t) z ->
  exists w, adjust d z = Some w /\ within (low d) (high d) w.
Proof.
  intros [R V] C H. unfold adjust.
  destruct ((low d <=? z) && (z <=? high d))%bool eqn:E.
  - rewrite Bool.andb_true_iff, !Z.leb_le in E. exists z. auto.
  - unfold acceptsBounds in C. apply Bool.andb_true_iff in C. destruct C as [_ C].
    destruct (modeOf d).
    + rewrite Bool.andb_true_iff, !Z.leb_le in C.
      apply Bool.andb_false_iff in E. rewrite !Z.leb_gt in E. unfold within in H. lia.
    + eexists. split; [reflexivity|apply wrap_range; auto].
    + eexists. split; [reflexivity|apply clamp_range; auto].
    + eexists. split; [reflexivity|apply bounce_range; auto].
    + eauto.
Qed.

Theorem assignment_safe g m u :
  organized g -> invariant g m -> checkOne g u = true ->
  canWrite (g (fst u)) = true /\
  (exists t, infer g (snd u) = Some t /\ compatible (tag t) (identity (g (fst u)))) /\
  exists m', execute g m u = Some m' /\ invariant g m'.
Proof.
  intros [O _] W C. unfold checkOne in C.
  destruct (infer g (snd u)) as [t|] eqn:T; try discriminate.
  pose proof (inference_sound (snd u) W T) as Bnd.
  destruct (adjust_sound _ (O (fst u)) C Bnd) as [w [A V]].
  unfold acceptsBounds in C. apply Bool.andb_true_iff in C.
  destruct C as [C _]. apply Bool.andb_true_iff in C. destruct C as [M N].
  split; [assumption|]. split.
  - exists t. split; auto using names_sound.
  - unfold execute. rewrite A. eexists. split; [reflexivity|].
    intro x. unfold update. destruct (Nat.eq_dec x (fst u)); [subst; auto|apply W].
Qed.
Theorem source_safety g m us :
  organized g -> invariant g m -> check g us = true ->
  exists m', run g m us = Some m' /\ invariant g m'.
Proof.
  intro O. revert m. induction us as [|u us IH]; intros m W C.
  - exists m. auto.
  - cbn in C. apply Bool.andb_true_iff in C. destruct C as [U T].
    destruct (assignment_safe u O W U) as [_ [_ [m' [E V]]]].
    cbn. rewrite E. apply IH; assumption.
Qed.
Corollary prefix_safe g m xs ys :
  organized g -> invariant g m -> check g (xs ++ ys) = true ->
  exists m', run g m xs = Some m' /\ invariant g m'.
Proof.
  unfold check. rewrite forallb_app, Bool.andb_true_iff.
  intros O W [C _]. apply source_safety; auto.
Qed.

Definition exampleLayout : layout := fun i =>
  if Nat.eqb i 0 then Slot (Some 0%nat) 0 23 Wrap true
  else Slot (Some 1%nat) 0 23 Require true.
Definition exampleMemory : memory := fun _ => 23.
Definition tick : assignment := (0%nat, Plus (Var 0%nat) (Num 1)).
Example example_legal : organized exampleLayout.
Proof.
  unfold organized, exampleLayout. split.
  - intro x. destruct (Nat.eqb x 0); split; cbn; auto; lia.
  - intros x y n. destruct (Nat.eqb x 0), (Nat.eqb y 0);
      cbn; intros; auto; congruence.
Qed.
Example example_valid : invariant exampleLayout exampleMemory.
Proof.
  intro x. unfold exampleLayout, exampleMemory, within.
  destruct (Nat.eqb x 0); cbn; lia.
Qed.
Example ticks_checked : check exampleLayout [tick; tick] = true.
Proof. reflexivity. Qed.
Example ticks_safe : exists m', run exampleLayout exampleMemory [tick; tick] = Some m' /\
    invariant exampleLayout m'.
Proof. apply source_safety; auto using example_legal, example_valid, ticks_checked. Qed.
Example ticks_result :
  option_map (fun m => m 0%nat) (run exampleLayout exampleMemory [tick; tick]) = Some 1.
Proof. reflexivity. Qed.
Example strict_overflow :
  check exampleLayout [(1%nat, Plus (Var 1%nat) (Num 1))] = false.
Proof. reflexivity. Qed.
Example distinct_names :
  infer exampleLayout (Plus (Var 0%nat) (Var 1%nat)) = None.
Proof. reflexivity. Qed.
Example explicit_conversion :
  check exampleLayout [(1%nat, Strip (Var 0%nat))] = true.
Proof. reflexivity. Qed.
End Source.

