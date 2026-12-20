(* Resolved statements. A line event contains the observed values before
   formatting. The trace persists across failures in later statements. *)
From Coq Require Import List Bool Arith Lia.
Require Import Kakoi Domains Effects Programs.
Import ListNotations.
Set Implicit Arguments.

Definition evalCode F mode e s :=
  popResult (execute F (compile mode e Done) [] s).
Definition group := (list packet * state)%type.
Fixpoint prepare F mode (es : list term) s : run group :=
  match es with
  | [] => Some (ok ([],s))
  | e::tail => nextR (evalCode F mode e s) (fun z =>
        nextR (prepare F mode tail (snd z)) (fun w =>
             Some (ok (fst z::fst w,snd w))))
  end.
Inductive arguments (M : mutability) (D : table) (a : access) :
    scope -> list term -> list sort -> scope -> Prop :=
| NoArgs K : arguments M D a K [] [] K
| MoreArgs K e A J es As H :
    typed M D a K e A J -> arguments M D a J es As H ->
    arguments M D a K (e::es) (A::As) H.
Definition conforms (A : sort) (p : packet) := A (raw p).
Definition ready As J (g : group) :=
  Forall2 conforms As (fst g) /\ holds J (snd g).
Theorem prepare_safe M D a K es As J F :
  arguments M D a K es As J -> obeys F D -> forall s, holds K s ->
  supports (ready As J) (prepare F a es s).
Proof.
  intros T O. induction T; intros s W; cbn [prepare].
  - split; [constructor|exact W].
  - unfold evalCode at 1. rewrite closed_code.
    eapply sequence_safe; [apply (term_safety H0 O W)|].
    intros [p t] [V R]. eapply sequence_safe; [apply IHT; exact R|].
    intros [vs u] [U Q]. split; [constructor|]; assumption.
Qed.

Fixpoint formals (i : nat) (ts : list sort) :=
  match ts with [] => empty | t::tail => mark (formals (S i) tail) i t end.
Fixpoint slotsFor (i : nat) (vs : list packet) : locals :=
  match vs with [] => fun _ => None
  | p::tail => update (slotsFor (S i) tail) i (Some (Box (raw p) (rights p))) end.
Lemma parameters_valid ts vs :
  Forall2 conforms ts vs -> forall s i,
  holds (formals i ts) (newSlots s (slotsFor i vs)).
Proof.
  induction 1; intros s i; cbn [formals slotsFor].
  - intros x A E. discriminate.
  - apply (@installed (formals (S i) l) (newSlots s (slotsFor (S i) l')) i x
            (Box (raw y) (rights y))); auto.
Qed.
Definition timely t (vs : list packet) :=
  forallb (fun p => before t (expiry (rights p))) vs.
Theorem all_live t vs : timely t vs = true <->
  forall p, In p vs -> before t (expiry (rights p)) = true.
Proof. apply forallb_forall. Qed.

Inductive stmt :=
| Return (e : term)
| Do (e : term) (tail : stmt)
| BranchOn (g : term) (yes no : stmt)
| PrintLine (es : list term) (tail : stmt)
| Enter (actuals : list term) (callee : stmt).
Definition trace := list (list datum).
Definition execution := (trace * output)%type.
Definition resume {A} (r : run A) (f : A -> execution) : execution :=
  match r with
  | Some (ok v) => f v | None => ([],None)
  | Some (fail e) => ([],Some (fail e)) | Some stuck => ([],Some stuck)
  end.
Definition reject : execution := ([],Some (fail DeadlineReached)).
Definition emitLine vs (r : execution) := (map raw vs::fst r,snd r).
Fixpoint interpret F st s : execution :=
  match st with
  | Return e => ([],evalCode F Transfer e s)
  | Do e k => resume (evalCode F Observe e s) (fun z => interpret F k (snd z))
  | BranchOn g y n => resume (evalCode F Observe g s) (fun z =>
      if before (now (snd z)) (expiry (rights (fst z))) then
        match raw (fst z) with Truth b => interpret F (if b then y else n) (snd z)
                             | _ => ([],Some stuck) end
      else reject)
  | PrintLine es k => resume (prepare F Observe es s) (fun z =>
      if timely (now (snd z)) (fst z)
      then emitLine (fst z) (interpret F k (snd z)) else reject)
  | Enter es body => resume (prepare F Transfer es s) (fun z =>
      if timely (now (snd z)) (fst z) then
        let res := interpret F body (newSlots (snd z) (slotsFor 0 (fst z))) in
        (fst res,restore (snd z) (snd res))
      else reject)
  end.
Inductive block (M : mutability) (D : table) : scope -> stmt -> sort -> Prop :=
| Returns K e A J : typed M D Transfer K e A J -> block M D K (Return e) A
| Discard K e J k A : typed M D Observe K e void J -> block M D J k A ->
    block M D K (Do e k) A
| ChooseBranch K g J y n A : typed M D Observe K g bools J ->
    block M D J y A -> block M D J n A -> block M D K (BranchOn g y n) A
| OutputLine K es As J k A : arguments M D Observe K es As J ->
    block M D J k A -> block M D K (PrintLine es k) A
| TailCall K es As J body A : arguments M D Transfer K es As J ->
    block M D (formals 0 As) body A -> block M D K (Enter es body) A.
Definition returns (A : sort) (r : execution) := supports (post empty A) (snd r).
Lemma resume_safe {B} (P : B -> Prop) A r f :
  supports P r -> (forall x, P x -> returns A (f x)) -> returns A (resume r f).
Proof. destruct r as [[x|e|]|]; cbn; auto. Qed.
Lemma blank s : holds empty s.
Proof. intros ? ? E. discriminate. Qed.
Theorem block_safe M D K st A F :
  block M D K st A -> obeys F D -> forall s, holds K s ->
    returns A (interpret F st s).
Proof.
  intros T O. induction T; intros s W; cbn [interpret]; unfold evalCode; try rewrite closed_code.
  - pose proof (term_safety H O W) as R. unfold returns. cbn [snd].
    destruct (evalTerm _ _ _ _) as [[[p t]| |]|]; cbn in *; auto.
    split; [apply R|apply blank].
  - eapply resume_safe; [apply (term_safety H O W)|].
    intros [p t] [_ U]. apply IHT. exact U.
  - eapply resume_safe; [apply (term_safety H O W)|].
    intros [p t] [[b E] U]. rewrite E. destruct (before _ _); [destruct b; auto|exact Logic.I].
  - eapply resume_safe; [apply (prepare_safe H O W)|].
    intros [ps t] [_ U]. destruct (timely _ _); [apply IHT; exact U|exact Logic.I].
  - eapply resume_safe; [apply (prepare_safe H O W)|].
    intros [ps t] [P U]. destruct (timely _ _); [|exact Logic.I].
    apply (@restore_valid t empty empty A); [apply blank|].
    apply IHT. apply parameters_valid. exact P.
Qed.

(* Unroll finite enumeration in order. A body is a statement with an
   explicit continuation. An early return discards the continuation. *)
Fixpoint repeatBody (xs : list datum) (body : datum -> stmt -> stmt) k :=
  match xs with [] => k | v::vs => body v (repeatBody vs body k) end.
Theorem loop_checked M D K A (T : sort) xs body k :
  Forall T xs -> block M D K k A ->
  (forall v cont, T v -> block M D K cont A -> block M D K (body v cont) A) ->
  block M D K (repeatBody xs body k) A.
Proof. induction 1; cbn; auto. Qed.
Theorem statements_safe M D K A P st s depth :
  wellLinked M D P -> block M D K st A -> holds K s ->
  let r := interpret (compiledCalls (compileBodies P) depth) st s in
    snd r <> Some stuck /\
    forall p t, snd r = Some (ok (p,t)) -> A (raw p).
Proof.
  intros L T W r.
  assert (O : obeys (compiledCalls (compileBodies P) depth) D).
  { intros f p u H V B. rewrite calls_agree. apply (recursion_safe L depth); auto. }
  assert (R : returns A r) by exact (block_safe T O W).
  unfold returns in R. split.
  - intro E. rewrite E in R. exact R.
  - intros p t E. rewrite E in R. apply R.
Qed.
