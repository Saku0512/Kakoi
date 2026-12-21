From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Frontend Patterns DraftText DraftPatterns.
Import ListNotations Pattern.
Open Scope nat_scope.

Fixpoint compileForm r :=
  match r with
  | Letter x => Class (Nat.eqb x)
  | Wild => Class (fun _ => true)
  | Ranges neg rs => Class (matchesClass neg rs)
  | Either a b => Alt (compileForm a) (compileForm b)
  | Together a b => Cat (compileForm a) (compileForm b)
  | Copies lo None a => atLeast lo (compileForm a)
  | Copies lo (Some hi) a => bounded lo hi (compileForm a)
  end.
Lemma closure_count r w :
  closure (lang r) w <-> exists n, lang (times n r) w.
Proof.
  split.
  - induction 1 as [|c cs t H _ [n N]].
    + exists 0. reflexivity.
    + exists (S n),(c::cs),t. auto.
  - intros [n N]. revert w N. induction n;intros w H.
    + cbn in H. subst. constructor.
    + destruct H as [a [b [-> [A B]]]]. destruct a.
      * exact (IHn _ B).
      * apply RepeatWord;auto.
Qed.
Lemma split_count r n m w :
  lang (times (n+m) r) w <-> Pattern.concat (lang (times n r)) (lang (times m r)) w.
Proof.
  revert w. induction n;intro w;cbn [Nat.add times lang].
  - split;[intro H;exists [],w;auto|intros [u [v [-> [-> V]]]];exact V].
  - split.
    + intros [u [v [-> [U V]]]]. apply IHn in V as [x [y [-> [X Y]]]].
      exists (u++x),y. rewrite app_assoc. split;auto. split;auto. exists u,x. auto.
    + intros [u [v [-> [[x [y [-> [X Y]]]] V]]]].
      exists x,(y++v). rewrite app_assoc. split;auto. split;auto. apply IHn. exists y,v. auto.
Qed.
Lemma lower_count r lo w : lang (atLeast lo r) w <->
  exists n, lo <= n /\ lang (times n r) w.
Proof.
  split.
  - intros [x [y [-> [A B]]]]. apply closure_count in B as [m M].
    exists (lo+m). split;[lia|apply split_count;exists x,y;auto].
  - intros [n [L N]]. replace n with (lo+(n-lo)) in N by lia.
    apply split_count in N as [x [y [-> [A B]]]]. exists x,y.
    split;auto. split;auto. apply closure_count. eauto.
Qed.
Lemma between_count r lo hi w : lo <= hi -> (lang (bounded lo hi r) w <->
  exists n, lo <= n /\ n <= hi /\ lang (times n r) w).
Proof.
  intro L. split.
  - intros [x [y [-> [A B]]]]. apply bounded_count in B as [m [U M]].
    exists (lo+m). split;[lia|split;[lia|apply split_count;exists x,y;auto]].
  - intros [n [A [B N]]]. replace n with (lo+(n-lo)) in N by lia.
    apply split_count in N as [x [y [-> [X Y]]]]. exists x,y.
    split;auto. split;auto. apply bounded_count. exists (n-lo). split;auto;lia.
Qed.
Lemma repetition r P (I:forall w, lang r w <-> P w) n w :
  lang (times n r) w <-> pieces P n w.
Proof.
  rewrite quantified_count. unfold pieces.
  split;intros [ws [L [F E]]];exists ws;split;auto;split;auto;
    rewrite Forall_forall in *;intros x X;apply I;auto.
Qed.

Theorem language_exact r : legal r -> forall w, lang (compileForm r) w <-> accepts r w.
Proof.
  induction r as [x| |neg rs|a I b J|a I b J|lo hi a I];intros L w;
    cbn [compileForm lang accepts legal] in *.
  - split;[intros [y [-> E]];now apply Nat.eqb_eq in E as ->|intros ->;exists x;auto using Nat.eqb_refl].
  - firstorder.
  - destruct neg;unfold inClass;setoid_rewrite member_exact || setoid_rewrite complement_exact;tauto.
  - rewrite I,J;tauto.
  - destruct L as [A B]. specialize (I A). specialize (J B). unfold Pattern.concat.
    setoid_rewrite I. setoid_rewrite J. reflexivity.
  - destruct L as [A B]. specialize (I A). destruct hi as [h|].
    + rewrite between_count by exact B. setoid_rewrite (repetition _ _ I). reflexivity.
    + rewrite lower_count. setoid_rewrite (repetition _ _ I). split;intros [n H];exists n;tauto.
Qed.
Lemma valid_scalar n : scalarb n = true <-> scalarValue (Z.of_nat n).
Proof. unfold scalarb,scalarValue. rewrite andb_true_iff,orb_true_iff,Z.leb_le,!Z.ltb_lt. lia. Qed.
Lemma valid_class neg rs : characterClass neg rs = Some (Class (matchesClass neg rs)) <->
  legal (Ranges neg rs).
Proof.
  cbn [legal]. destruct rs as [|r rs];[split;[discriminate|tauto]|].
  assert (F:forallb rangeOK (r::rs) = true <-> Forall validRange (r::rs)).
  { rewrite forallb_forall,Forall_forall. unfold rangeOK,validRange.
    setoid_rewrite andb_true_iff. setoid_rewrite andb_true_iff.
    setoid_rewrite valid_scalar. setoid_rewrite Nat.leb_le. split;intros H x X;specialize (H x X);tauto. }
  unfold characterClass. rewrite <- F. destruct (forallb _ _);intuition congruence.
Qed.

(* Every tree has an unambiguous token spelling. Parentheses preserve
   tree shape, independently of precedence and previous scan state. *)
Fixpoint spelling (f:form) : list token :=
  match f with
  | Letter c => [Glyph c]
  | Wild => [AnyScalar]
  | Ranges n rs => [Bracket n rs]
  | Either a b => OpenGroup :: spelling a ++ Separator :: spelling b ++ [CloseGroup]
  | Together a b => OpenGroup :: spelling a ++ spelling b ++ [CloseGroup]
  | Copies l h a => OpenGroup :: spelling a ++
      [Quantify (match h with Some n => Between l n | None => Lower l end); CloseGroup]
  end.
Theorem group_scan f : legal f -> forall ts l ps,
  scan (spelling f ++ ts) l ps = scan ts (appendAtom l (compileForm f)) ps.
Proof.
  induction f as [x| |neg rs|a I b J|a I b J|lo hi a I];intros L ts l ps;
    cbn [spelling app scan compileForm].
  - now rewrite (proj2 (valid_scalar x) L).
  - reflexivity.
  - now rewrite (proj2 (valid_class neg rs) L).
  - destruct L as [A B]. rewrite <- app_assoc,I by assumption.
    cbn [app scan seal appendAtom start merge latest choices sequence]. rewrite <- app_assoc,J by assumption. reflexivity.
  - destruct L as [A B]. rewrite <- !app_assoc,I,J by assumption. reflexivity.
  - destruct L as [A B]. rewrite <- app_assoc,I by assumption.
    destruct hi as [n|];[|reflexivity].
    cbn [app scan modify quantify appendAtom start latest quantified]. now rewrite (proj2 (Nat.leb_le lo n) B).
Qed.
Theorem pattern_exact f w : legal f ->
  (Patterns.check (BeginAnchor::spelling f ++ [EndAnchor]) w = Some true <-> accepts f w).
Proof.
  intro L. unfold Patterns.check,parse. rewrite group_scan by assumption.
  change (Some (matches (compileForm f) w) = Some true <-> accepts f w).
  rewrite <- (language_exact _ L), <- full_match. intuition congruence.
Qed.
