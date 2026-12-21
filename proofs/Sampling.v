(* Finite uniform input words. Only complete blocks are usable.
   Rejection consumes a word but does not produce a sample. *)
From Coq Require Import List Arith Bool Lia ZArith.
Require Import Kakoi Domains Probability Runtime Actions Calls Language.
Import ListNotations.
Open Scope nat_scope.

Definition limit width n := (width / n) * n.
Definition attempt (xs : list datum) width word :=
  if word <? limit width (length xs) then choose xs word else None.
Fixpoint drawFrom xs width words :=
  match words with
  | [] => None
  | u::more => match attempt xs width u with
    | Some v => Some (v,more)
    | None => drawFrom xs width more end end.
Lemma choose_block xs k :
  map (choose xs) (seq (k * length xs) (length xs)) = map Some xs.
Proof.
  apply nth_error_ext. intro i. rewrite !nth_error_map,nth_error_seq.
  destruct (i <? length xs) eqn:H.
  - apply Nat.ltb_lt in H. cbn [option_map]. unfold choose.
    rewrite Nat.add_comm, Nat.Div0.mod_add, Nat.mod_small by lia.
    destruct (nth_error xs i) eqn:E; [reflexivity|apply nth_error_None in E; lia].
  - apply Nat.ltb_ge in H. apply nth_error_None in H. now rewrite H.
Qed.
Lemma complete_blocks xs k :
  map (choose xs) (seq 0 (k * length xs)) = copies k (map Some xs).
Proof.
  induction k; [reflexivity|]. rewrite Nat.mul_succ_l,seq_app,map_app,IHk.
  rewrite Nat.add_0_l,choose_block. clear IHk.
  induction k; cbn [copies]; [symmetry; apply app_nil_r|]. rewrite <- app_assoc. now rewrite IHk.
Qed.
Theorem unbiased_attempt xs width :
  xs <> [] ->
  map (attempt xs width) (seq 0 width) =
    copies (width / length xs) (map Some xs) ++ repeat None (width mod length xs).
Proof.
  intro E. assert (N : length xs <> 0) by (destruct xs; cbn; congruence).
  assert (D : width = limit width (length xs) + width mod length xs).
  { unfold limit. rewrite Nat.mul_comm. apply Nat.div_mod. assumption. }
  set (cut := limit width (length xs)).
  replace (seq 0 width) with (seq 0 cut ++ seq cut (width mod length xs)).
  2: { rewrite D at 2. rewrite seq_app. reflexivity. }
  rewrite map_app. f_equal.
  - rewrite <- complete_blocks. apply map_ext_in. intros i I. apply in_seq in I.
    unfold attempt. fold cut. unfold cut,limit in *. rewrite (proj2 (Nat.ltb_lt i ((width / length xs) * length xs)) ltac:(lia)). reflexivity.
  - apply nth_error_ext. intro i. rewrite nth_error_map,nth_error_seq.
    destruct (i <? width mod length xs) eqn:H.
    + apply Nat.ltb_lt in H. rewrite nth_error_repeat by assumption.
      cbn [option_map]. unfold attempt. fold cut.
      rewrite (proj2 (Nat.ltb_ge (cut+i) cut) ltac:(lia)). reflexivity.
    + apply Nat.ltb_ge in H. symmetry. apply nth_error_None. now rewrite repeat_length.
Qed.
Lemma attempt_sound (A : sort) xs width word v :
  Forall A xs -> attempt xs width word = Some v -> A v.
Proof.
  intros F. unfold attempt,choose. destruct (_ <? _); [|discriminate].
  intro H. rewrite Forall_forall in F. apply F. eapply nth_error_In; eauto.
Qed.
Theorem sample_sound (A : sort) xs width words v rest :
  Forall A xs -> drawFrom xs width words = Some (v,rest) ->
  A v /\ exists used word, words = used ++ word::rest /\
    Forall (fun u => attempt xs width u = None) used /\ attempt xs width word = Some v.
Proof.
  intros F. induction words as [|u ws IH]; cbn; [discriminate|].
  destruct (attempt xs width u) eqn:E; intro H.
  - inversion H; subst. split; [eapply attempt_sound; eauto|].
    exists [],u. auto.
  - destruct (IH H) as [V [used [word [P [Q R]]]]]. split; auto.
    exists (u::used),word. cbn. split; [now rewrite P|auto].
Qed.

(* Source of weighted decisions. A let stores the selected bit once.
   Looking up that bit, including twice in the same event, never resamples. *)
Inductive comparison :=
| Constant (b : bool) | Bound (x : nat)
| Negate (e : comparison) | AndThen (a b : comparison)
| Same (a b : comparison).
Fixpoint decide (env : list bool) e :=
  match e with
  | Constant b => Some b
  | Bound i => nth_error env i
  | Negate a => option_map negb (decide env a)
  | AndThen a b =>
    match decide env a with Some true => decide env b | other => other end
  | Same a b =>
    match decide env a,decide env b with
    | Some x,Some y => Some (Bool.eqb x y) | _,_ => None end end.
Inductive experiment :=
| Event (e : comparison)
| LetDraw (yes no : positive) (tail : experiment)
| When (e : comparison) (yes no : experiment).
Fixpoint plan env exp :=
  match exp with
  | Event e => match decide env e with
    | Some b => Chance.Leaf b | None => Chance.Invalid end
  | LetDraw a b k => Chance.Fork a b (plan (true::env) k) (plan (false::env) k)
  | When e y n => match decide env e with
    | Some true => plan env y | Some false => plan env n | None => Chance.Invalid end end.
Fixpoint outcomes env exp :=
  match exp with
  | Event e => option_map (fun b => [b]) (decide env e)
  | LetDraw a b k =>
    match outcomes (true::env) k,outcomes (false::env) k with
    | Some l,Some r =>
      Some (copies (Pos.to_nat a * length r) l ++ copies (Pos.to_nat b * length l) r)
    | _,_ => None end
  | When e y n => match decide env e with
    | Some true => outcomes env y | Some false => outcomes env n | None => None end end.
Lemma enumerate_plan env exp : enumerate (plan env exp) = outcomes env exp.
Proof.
  revert env. induction exp; intro env; cbn.
  - destruct (decide env e); reflexivity.
  - now rewrite !IHexp.
  - destruct (decide env e) as [[|]|]; auto.
Qed.
Theorem probability_counts env exp :
  Chance.count (plan env exp) =
  option_map (fun xs => (successes xs,length xs)) (outcomes env exp).
Proof. rewrite weights_exact, enumerate_plan. reflexivity. Qed.
Theorem probability_typed M K exp xs :
  outcomes [] exp = Some xs -> typed M K (Odds (plan [] exp)) ratios K.
Proof.
  intro E. apply Counted, Chance.exact_paths. rewrite probability_counts,E. eexists. reflexivity.
Qed.
Example reuse_is_certain :
  Chance.count (plan [] (LetDraw 1 1 (Event (Same (Bound 0) (Bound 0))))) = Some (2,2).
Proof. reflexivity. Qed.
Example independent_is_half :
  Chance.count (plan [] (LetDraw 1 1 (LetDraw 1 1 (Event (Same (Bound 0) (Bound 1)))))) =
  Some (4,8).
Proof. reflexivity. Qed.
Example partial_word_block :
  map (attempt [Int 1;Int 2;Int 3] 8) (seq 0 8) =
  [Some (Int 1);Some (Int 2);Some (Int 3);Some (Int 1);Some (Int 2);Some (Int 3);None;None].
Proof. reflexivity. Qed.
