(* Prefix recognition for recursive EBNF. A token carries all its legal
   terminal labels, for example [Id; a contextual keyword]. This stage
   deliberately returns every parse endpoint before disambiguation. *)
From Coq Require Import List Arith Bool Lia String.
Import ListNotations.
Set Implicit Arguments.
Open Scope nat_scope.

Inductive pattern :=
| Empty
| Terminal (label : string)
| Link (name : string)
| Either (a b : pattern)
| Then (a b : pattern)
| Many (a : pattern).
Definition grammar := string -> pattern.
Definition input := list (list string).
Section Grammar.
Variable G : grammar.
Inductive derives : pattern -> input -> input -> Prop :=
| Skip xs : derives Empty xs xs
| Token t ts xs : In t ts -> derives (Terminal t) (ts::xs) xs
| Rule n xs ys : derives (G n) xs ys -> derives (Link n) xs ys
| Left p q xs ys : derives p xs ys -> derives (Either p q) xs ys
| Right p q xs ys : derives q xs ys -> derives (Either p q) xs ys
| Pair p q xs mid ys : derives p xs mid -> derives q mid ys -> derives (Then p q) xs ys
| Nil p xs : derives (Many p) xs xs
| More p xs mid ys :
    derives p xs mid -> derives (Many p) mid ys -> derives (Many p) xs ys.

Fixpoint recognize fuel pat (xs : input) : list input :=
  match fuel with
  | 0 => []
  | S k =>
    match pat with
    | Empty => [xs]
    | Terminal t =>
      match xs with
      | [] => []
      | ts::rest => if in_dec string_dec t ts then [rest] else [] end
    | Link n => recognize k (G n) xs
    | Either a b => recognize k a xs ++ recognize k b xs
    | Then a b => flat_map (recognize k b) (recognize k a xs)
    | Many a => xs :: flat_map (recognize k (Many a)) (recognize k a xs)
    end end.

Theorem recognize_sound fuel pat xs ys :
  In ys (recognize fuel pat xs) -> derives pat xs ys.
Proof.
  revert pat xs ys. induction fuel as [|k IH]; intros pat xs ys E; cbn in E;
    [contradiction|]. destruct pat; cbn in E.
  - destruct E as [<-|[]]. constructor.
  - destruct xs as [|ts rest]; [contradiction|]. destruct in_dec; [|contradiction].
    destruct E as [<-|[]]. constructor. assumption.
  - constructor. auto.
  - apply in_app_or in E as [L|R]; [apply Left|apply Right]; auto.
  - apply in_flat_map in E as [mid [A B]]. eapply Pair; eauto.
  - destruct E as [<-|E]; [constructor|].
    apply in_flat_map in E as [mid [A B]]. eapply More; eauto.
Qed.
Theorem recognize_complete pat xs ys :
  derives pat xs ys -> exists n, forall m, n <= m -> In ys (recognize m pat xs).
Proof.
  induction 1.
  - exists 1. intros [|k] B; [lia|cbn;auto].
  - exists 1. intros [|k] B; [lia|]. cbn. destruct in_dec; [now left|contradiction].
  - destruct IHderives as [n0 I]. exists (S n0). intros [|k] B; [lia|]. cbn. apply I; lia.
  - destruct IHderives as [n I]. exists (S n). intros [|k] B; [lia|].
    cbn. apply in_or_app. left. apply I. lia.
  - destruct IHderives as [n I]. exists (S n). intros [|k] B; [lia|].
    cbn. apply in_or_app. right. apply I. lia.
  - destruct IHderives1 as [a A], IHderives2 as [b B].
    exists (S (Nat.max a b)). intros [|k] E; [lia|].
    cbn. apply in_flat_map. exists mid. split; [apply A|apply B]; lia.
  - exists 1. intros [|k] E; [lia|cbn;auto].
  - destruct IHderives1 as [a A], IHderives2 as [b B].
    exists (S (Nat.max a b)). intros [|k] E; [lia|].
    cbn. right. apply in_flat_map. exists mid. split; [apply A|apply B]; lia.
Qed.
Definition accepts n pat xs :=
  existsb (fun ys => match ys with [] => true | _ => false end) (recognize n pat xs).
Theorem full_input pat xs :
  (exists n, accepts n pat xs = true) <-> derives pat xs [].
Proof.
  unfold accepts. split.
  - intros [n E]. apply existsb_exists in E as [[|x ys] [I V]]; [|discriminate].
    eapply recognize_sound; eauto.
  - intros E. apply recognize_complete in E as [n N]. exists n.
    apply existsb_exists. exists []. split; [apply N; lia|reflexivity].
Qed.
End Grammar.
