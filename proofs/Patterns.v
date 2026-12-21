(* Regex parser over decoded scalars, character-class intervals and
   quantifier tokens. Escapes are resolved before this stage. *)
From Coq Require Import List Arith Bool Lia.
Require Import Kakoi Domains Frontend.
Import ListNotations Pattern.
Open Scope nat_scope.

Definition span := (nat * nat)%type.
Definition rangeOK (r : span) :=
  scalarb (fst r) && scalarb (snd r) && (fst r <=? snd r).
Definition contains (r : span) x := (fst r <=? x) && (x <=? snd r).
Definition matchesClass complement rs x :=
  xorb complement (existsb (fun r => contains r x) rs).
Definition characterClass complement rs :=
  match rs with [] => None
  | _ => if forallb rangeOK rs then Some (Class (matchesClass complement rs)) else None end.
Lemma member_exact rs x :
  matchesClass false rs x = true <->
  exists a b, In (a,b) rs /\ a <= x <= b.
Proof.
  unfold matchesClass. cbn. rewrite existsb_exists. split.
  - intros [[a b] [R C]]. unfold contains in C. cbn in C.
    rewrite andb_true_iff,!Nat.leb_le in C. eauto.
  - intros [a [b [R C]]]. exists (a,b). split; auto.
    unfold contains. cbn. now rewrite andb_true_iff,!Nat.leb_le.
Qed.
Lemma complement_exact rs x :
  matchesClass true rs x = true <->
  ~exists a b, In (a,b) rs /\ a <= x <= b.
Proof.
  rewrite <- member_exact. unfold matchesClass. destruct (existsb _ _); cbn; intuition discriminate.
Qed.

Inductive quantifier :=
| Optional | ZeroPlus | OnePlus | Exactly (n : nat)
| Lower (n : nat) | Between (lo hi : nat).
Definition quantify q r :=
  match q with
  | Optional => Some (Alt Eps r)
  | ZeroPlus => Some (Star r)
  | OnePlus => Some (Cat r (Star r))
  | Exactly n => Some (times n r)
  | Lower n => Some (atLeast n r)
  | Between lo hi => if lo <=? hi then Some (bounded lo hi r) else None end.

Inductive token :=
| BeginAnchor | EndAnchor | OpenGroup | CloseGroup | Separator
| Glyph (c : nat) | AnyScalar | Bracket (negated : bool) (ranges : list span)
| Quantify (q : quantifier).
Record level := Level {
  choices : option regex ; sequence : option regex ; latest : option regex ; quantified : bool
}.
Definition start := Level None None None false.
Definition merge (op : regex -> regex -> regex) prior r := match prior with
  | None => r | Some s => op s r end.
Definition appendAtom l r :=
  let previous := match latest l with
    | None => sequence l
    | Some s => Some (merge Cat (sequence l) s) end in
  Level (choices l) previous (Some r) false.
Definition seal l := match latest l with
  | None => None
  | Some r => Some (merge Alt (choices l) (merge Cat (sequence l) r)) end.
Definition modify l q :=
  match latest l,quantified l with
  | Some r,false => option_map (fun s => Level (choices l) (sequence l) (Some s) true)
                                  (quantify q r)
  | _,_ => None end.
Definition finish l (parents : list level) :=
  match parents with [] => seal l | _ => None end.
Fixpoint scan ts l parents :=
  match ts with
  | [] | [EndAnchor] => finish l parents
  | Glyph c::rest =>
    if scalarb c then scan rest (appendAtom l (Class (Nat.eqb c))) parents else None
  | AnyScalar::rest => scan rest (appendAtom l (Class (fun _ => true))) parents
  | Bracket neg rs::rest =>
    match characterClass neg rs with
    | Some r => scan rest (appendAtom l r) parents | None => None end
  | Separator::rest =>
    match seal l with
    | Some r => scan rest (Level (Some r) None None false) parents | None => None end
  | OpenGroup::rest => scan rest start (l::parents)
  | CloseGroup::rest =>
    match parents,seal l with
    | p::ps,Some r => scan rest (appendAtom p r) ps
    | _,_ => None end
  | Quantify q::rest =>
    match modify l q with
    | Some m => scan rest m parents | None => None end
  | _ => None end.
Definition parse ts := match ts with
  | BeginAnchor::rest => scan rest start [] | _ => scan ts start [] end.
Theorem single_postfix a b ts l ps : scan (Quantify a::Quantify b::ts) l ps = None.
Proof.
  cbn [scan]. unfold modify at 1. destruct (latest l), (quantified l); try reflexivity.
  destruct (quantify _ _); reflexivity.
Qed.
Theorem no_empty_alternative ts ps :
  scan (Separator::ts) start ps = None.
Proof. reflexivity. Qed.
Theorem quantified_count n r s :
  lang (times n r) s <->
  exists words, length words = n /\ Forall (lang r) words /\ s = List.concat words.
Proof.
  revert s. induction n; intro s; cbn [times lang].
  - split; [intros ->;exists [];auto|].
    intros [[|x xs] [E [_ V]]]; [exact V|discriminate].
  - split.
    + intros [a [b [-> [A B]]]]. apply IHn in B as [ws [L [T ->]]].
      exists (a::ws). cbn. auto.
    + intros [[|a ws] [E [V ->]]]; [discriminate|].
      inversion V; subst. cbn in E. inversion E.
      exists a,(List.concat ws). split; [reflexivity|]. split; [assumption|].
      rewrite H0. apply IHn. exists ws. auto.
Qed.
Theorem bounded_count n r s : lang (upto n r) s <->
  exists m, m <= n /\ lang (times m r) s.
Proof.
  revert s. induction n; intro s; cbn [upto lang].
  - split; [intros E; exists 0;auto|intros [[|m] [L V]];[exact V|lia]].
  - split.
    + intros [E|[a [b [-> [A B]]]]].
      * exists 0. split; [lia|exact E].
      * apply IHn in B as [m [L V]]. exists (S m). split; [lia|].
        exists a,b. auto.
    + intros [[|m] [L V]]; [left;exact V|].
      right. destruct V as [a [b [-> [A B]]]]. exists a,b. split; [reflexivity|].
      split; [exact A|]. apply IHn. exists m. auto with arith.
Qed.
Definition check ts s := option_map (fun r => matches r s) (parse ts).
Theorem parsed_match ts s :
  check ts s = Some true <-> exists r, parse ts = Some r /\ lang r s.
Proof.
  unfold check. destruct (parse ts) as [r|] eqn:E.
  - cbn [option_map]. split.
    + intro M. exists r. split; [reflexivity|apply full_match; congruence].
    + intros [v [H V]]. inversion H; subst. apply full_match in V. congruence.
  - split; [discriminate|intros [r [H _]]; discriminate].
Qed.
Example match_range :
  check [BeginAnchor;OpenGroup;Bracket false [(65,90)];Separator;Glyph 95;
         CloseGroup;Quantify (Between 1 3);EndAnchor] [65;95;90] = Some true.
Proof. reflexivity. Qed.
Example no_unclosed_group : parse [OpenGroup;Glyph 65] = None.
Proof. reflexivity. Qed.
Example reject_descending : parse [Bracket false [(90,65)]] = None.
Proof. reflexivity. Qed.
