From Coq Require Import List ZArith QArith.QArith QArith.Qcanon Lia.
Require Import Kakoi Domains.
Import ListNotations Chance.
Open Scope nat_scope.

(* An independent semantics expands every branch to equally many tickets
   per unit weight, even if the two subtrees have different denominators. *)
Fixpoint copies {A} (k : nat) (xs : list A) :=
  match k with 0 => [] | S n => xs ++ copies n xs end.
Lemma copies_length {A} n (xs : list A) :
  length (copies n xs) = n * length xs.
Proof. induction n; cbn; [reflexivity|rewrite length_app, IHn; auto]. Qed.
Lemma copies_filter {A} n (xs : list A) (p : A -> bool) :
  filter p (copies n xs) = copies n (filter p xs).
Proof. induction n; cbn; [reflexivity|rewrite filter_app, IHn; auto]. Qed.
Fixpoint enumerate (t : tree) : option (list bool) :=
  match t with
  | Leaf b => Some [b]
  | Invalid => None
  | Fork a b l r =>
    match enumerate l, enumerate r with
    | Some xs, Some ys =>
      Some (copies (Pos.to_nat a * length ys) xs ++
            copies (Pos.to_nat b * length xs) ys)
    | _,_ => None end
  end.
Definition successes (xs : list bool) := length (filter (fun b => b) xs).
Theorem weights_exact t :
  count t = option_map (fun xs => (successes xs, length xs)) (enumerate t).
Proof.
  induction t; [destruct answer; reflexivity|reflexivity|].
  cbn [count enumerate]. rewrite IHt1, IHt2.
  destruct (enumerate t1) as [l|], (enumerate t2) as [r|]; try reflexivity.
  cbn [option_map mix]. unfold successes.
  rewrite filter_app, !copies_filter, !length_app, !copies_length.
  f_equal. f_equal; nia.
Qed.
Theorem odds_exact t xs : enumerate t = Some xs ->
  0 < length xs /\
  odds t = Some (Q2Qc (Z.of_nat (successes xs) # Pos.of_nat (length xs))).
Proof.
  intro H. pose proof (weights_exact t) as E. rewrite H in E. cbn in E.
  split; [exact (proj1 (count_bounds t E))|unfold odds; rewrite E; reflexivity].
Qed.

(* Multiplicity of tickets belonging to an event, without requiring
   decidable equality of Coq proof terms in rational values. *)
Fixpoint eventWeight (event : datum -> bool) (xs : list (datum * positive)) :=
  match xs with
  | [] => 0
  | (v,w)::rest => (if event v then Pos.to_nat w else 0) + eventWeight event rest
  end.
Lemma event_repeat (p : datum -> bool) v n :
  length (filter p (repeat v n)) = if p v then n else 0.
Proof. induction n; cbn; destruct (p v); cbn in *; congruence. Qed.
Theorem ticket_law event xs :
  length (filter event (tickets xs)) = eventWeight event xs.
Proof.
  unfold tickets. induction xs as [|[v w] xs IH]; [reflexivity|].
  cbn [flat_map eventWeight fst snd]. rewrite filter_app, length_app, event_repeat, IH.
  reflexivity.
Qed.
Theorem ticket_index xs n : n < length xs -> choose xs n = nth_error xs n.
Proof. intro N. unfold choose. rewrite Nat.mod_small; auto. Qed.

(* Deduplicate a finite list after a checked domain representation has
   supplied decidable equality. *)
Section Finite.
Variable A : Type.
Variable eqA : forall x y : A, {x = y} + {x <> y}.
Definition unique (xs : list A) := nodup eqA xs.
Lemma unique_exact xs x : In x (unique xs) <-> In x xs.
Proof. apply nodup_In. Qed.
Lemma no_duplicates xs : NoDup (unique xs).
Proof. apply NoDup_nodup. Qed.
Definition filterDomain (p : Sets.pred A) (xs : list A) :=
  fold_right (fun x acc =>
    match p x, acc with
    | Some true, Some rest => Some (x :: rest)
    | Some false, Some rest => Some rest
    | _,_ => None end) (Some []) (unique xs).
Theorem filter_exact p xs ys : filterDomain p xs = Some ys ->
  NoDup ys /\ forall x, In x ys <-> In x xs /\ p x = Some true.
Proof.
  unfold filterDomain. intro H.
  assert (N := no_duplicates xs).
  assert (M : forall x, In x xs <-> In x (unique xs)) by
    (intro; symmetry; apply unique_exact).
  enough (U : NoDup ys /\ forall x, In x ys <-> In x (unique xs) /\ p x = Some true).
  { split; [apply U|]. intro. rewrite M. apply U. }
  clear M. remember (unique xs) as zs. clear Heqzs. revert ys H.
  induction N as [|a zs F N IH]; intros ys H; cbn in H.
  - inversion H; subst. split; [constructor|cbn; tauto].
  - destruct (p a) as [[]|] eqn:E; try discriminate;
      match type of H with context [fold_right ?f ?z ?l] =>
        destruct (fold_right f z l) as [r|] eqn:V end;
      try discriminate; inversion H; subst;
      destruct (IH _ eq_refl) as [D W].
    + split.
      * constructor; [rewrite W; tauto|assumption].
      * intro x. cbn. rewrite W. intuition congruence.
    + split; [assumption|]. intro x. cbn. rewrite W. intuition congruence.
Qed.
End Finite.

