(* Additional Draft 0.2 fragments over the same tokens. *)
From Coq Require Import List Bool ZArith Lia.
Require Import Kakoi Domains Effects Programs Frontend Surface.
Import ListNotations.
Open Scope nat_scope.

(* Each arm of this function fragment returns a scalar. Lower a chain
   of else-if statements to nested conditional expressions. *)
Definition atom t :=
  match t with
  | Id x => Some (Ref x)
  | Digits n => Some (Number (Z.of_nat n))
  | TrueKw => Some (Boolean true)
  | FalseKw => Some (Boolean false)
  | _ => None end.
Fixpoint arms ts :=
  match ts with
  | [Lc;ReturnKw;v;Semi;Rc;Rc] => atom v
  | IfKw :: Lp :: g :: Rp :: Lc :: ReturnKw :: y :: Semi :: Rc :: ElseKw :: more =>
    match atom g, atom y, arms more with
    | Some guard,Some yes,Some no => Some (IfThen guard yes no)
    | _,_,_ => None end
  | _ => None end.
Definition parseFunction ts :=
  match ts with
  | FnKw :: Id f :: Lp :: Id x :: Colon :: BoolKw :: Rp ::
    ResultArrow :: IntKw :: Lc :: IfKw :: more =>
    option_map (Fn f x Bit Whole) (arms (IfKw :: more))
  | _ => None end.
Definition call f b := CallNamed (identifier f) (Boolean b).
Definition checkedFunction ts b :=
  match parseFunction ts with
  | None => None
  | Some f => if availEq (accept [f] (call f b)) (Some Whole) then Some f else None
  end.
Theorem function_tokens_safe ts b f depth bank clock entropy :
  checkedFunction ts b = Some f ->
  let r := runChecked [f] (call f b) depth bank clock entropy in
  r <> Some stuck /\
  (forall v s, r = Some (ok (v,s)) -> ints (raw v) /\ clock <= now s /\
                                       forall i, budget s i <= bank i).
Proof.
  unfold checkedFunction. destruct (parseFunction ts) as [d|]; [|discriminate].
  destruct (availEq _ _) as [E|]; inversion 1; subst.
  exact (proj2 (checked_execution [f] (call f b) bank clock entropy E depth)).
Qed.

(* A complete draw is never a primary. The count token incorporates the
   adjacent question mark, so a separate Digits token cannot be a count. *)
Inductive baseName := IntBase | Named (id : nat).
Inductive drawForm :=
| DrawAtom (count : option nat) (base : baseName) (point : option nat)
| IndexDraw (inner : drawForm) (index : nat)
| FieldDraw (inner : drawForm) (field : nat).
Definition drawHead t :=
  match t with Question => Some None | Counted n => Some (Some n) | _ => None end.
Definition typeHead t :=
  match t with IntKw => Some IntBase | Id i => Some (Named i) | _ => None end.
Definition drawAtom ts : option drawForm :=
  match ts with
  | h::t::rest =>
    match drawHead h,typeHead t with
    | Some n,Some base =>
      match rest with
      | [] => Some (DrawAtom n base None)
      | [Lb;Digits k;Rb] => Some (DrawAtom n base (Some k))
      | _ => None end
    | _,_ => None end
  | _ => None end.
Definition selectDraw d rest :=
  match rest with
  | [Lb;Digits i;Rb] => Some (IndexDraw d i)
  | [Dot;Id i] => Some (FieldDraw d i)
  | _ => None end.
Definition parseDraw ts :=
  match ts with
  | Lp::h::t::Rp::rest =>
    match drawAtom [h;t] with Some d => selectDraw d rest | _ => None end
  | Lp::h::t::Lb::Digits k::Rb::Rp::rest =>
    match drawAtom [h;t;Lb;Digits k;Rb] with
    | Some d => selectDraw d rest | _ => None end
  | _ => drawAtom ts end.
Theorem ungrouped_refines h t n base k :
  drawHead h = Some n -> typeHead t = Some base ->
  parseDraw [h;t;Lb;Digits k;Rb] = Some (DrawAtom n base (Some k)).
Proof.
  intros H T. destruct h; inversion H; subst; cbn; rewrite T; reflexivity.
Qed.
Theorem no_index_fallback h t n k i :
  drawHead h = Some n ->
  parseDraw [h;t;Lb;Digits k;Rb;Lb;Digits i;Rb] = None.
Proof.
  intros H. destruct h; inversion H; subst; cbn; destruct (typeHead t); reflexivity.
Qed.
Theorem grouped_selects h t n base i :
  drawHead h = Some n -> typeHead t = Some base ->
  parseDraw [Lp;h;t;Rp;Lb;Digits i;Rb] =
    Some (IndexDraw (DrawAtom n base None) i).
Proof. intros H T. cbn. rewrite H,T. reflexivity. Qed.

(* One uniform draw in an odds binding. A singleton needs no fork.
   For a longer interval, split off the tested point if present, or
   an arbitrary losing point if absent. All remaining outcomes lose. *)
Definition hit a b k := (a <=? k) && (k <=? b).
Definition event a b k :=
  match b-a with
  | 0 => Chance.Leaf (hit a b k)
  | S n => Chance.Fork 1%positive (Pos.of_succ_nat n)
             (Chance.Leaf (hit a b k)) (Chance.Leaf false) end.
Definition parseOdds ts :=
  match ts with
  | [LetKw; Id _; Colon; Id _; Assign; OddsKw; Lc;
     LetKw; Id x; Colon; IntKw; Lb; Digits a; Dots; Digits b; Rb; Assign;
       Question; IntKw; Lb; Digits a'; Dots; Digits b'; Rb; Semi;
     Id y; EqEq; Digits k; Rc; Semi] =>
    if (Nat.eqb a a' && Nat.eqb b b') then Some (x,y,a,b,k) else None
  | _ => None end.
Definition oddsBinding ts :=
  match parseOdds ts with
  | Some (x,y,a,b,k) =>
    if Nat.eqb x y && (a <=? b) then Some (a,b,k) else None
  | _ => None end.

Lemma event_counts a b k :
  Chance.count (event a b k) =
    Some ((if hit a b k then 1 else 0), b-a+1).
Proof.
  unfold event. destruct (b-a) as [|n].
  - reflexivity.
  - cbn [Chance.count Chance.mix]. rewrite SuccNat2Pos.id_succ.
    change (Pos.to_nat 1) with 1. destruct (hit a b k); f_equal; f_equal; lia.
Qed.

Theorem binding_counts ts a b k :
  oddsBinding ts = Some (a,b,k) ->
  let outcomes := seq a (b-a+1) in
  a <= b /\ Chance.count (event a b k) =
    Some (count_occ Nat.eq_dec outcomes k,length outcomes).
Proof.
  unfold oddsBinding. destruct (parseOdds ts) as [[[[[x y] l] h] t]|]; [|discriminate].
  destruct (_ && _) eqn:V; inversion 1; subst.
  apply andb_true_iff in V as [_ R]. apply Nat.leb_le in R.
  cbv zeta. split; [exact R|]. rewrite event_counts, length_seq.
  unfold hit. destruct (_ && _) eqn:E; f_equal; f_equal; symmetry.
  - apply (proj1 (NoDup_count_occ' Nat.eq_dec _) (seq_NoDup _ _)).
    apply in_seq. rewrite andb_true_iff, !Nat.leb_le in E. lia.
  - apply (proj1 (count_occ_not_In Nat.eq_dec _ _)).
    rewrite in_seq. rewrite andb_false_iff, !Nat.leb_gt in E. lia.
Qed.
