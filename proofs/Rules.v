(* Decidable evidence for structural literals and compositional operations. *)
From Coq Require Import Lia List Bool String ZArith Arith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language FamilyCheck
  Scanning Spans ModuleCheck.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Fixpoint inhabits (t : ty) (v : datum) : bool :=
  match t with
  | Vector u => match v with Array xs => forallb (inhabits u) xs | _ => false end
  | FieldOf i u us => match v with RecordData ((j,x)::xs) =>
    Nat.eqb i j && inhabits u x && inhabits us (RecordData xs) | _ => false end
  | Named _ u => inhabits u v
  | FamilyOf rs => match v with FamilyData i z => matches rs i z | _ => false end
  | Real64 => match v with Float f => valid_binary 53 1024 f | _ => false end
  | _ => acceptsDatum t v end.
Lemma inhabits_ok t v : inhabits t v = true -> meaning t v.
Proof.
  revert v. induction t;intros v E; try (apply datum_ok;exact E).
  - destruct v;try discriminate. eexists;split;[reflexivity|exact E].
  - destruct v;try discriminate. exists xs;split;auto.
    apply Forall_forall. intros x H. apply IHt. exact (proj1 (forallb_forall _ _) E _ H).
  - destruct v;try discriminate. destruct fields as [|[j x] xs];[discriminate|].
    cbn [inhabits] in E. rewrite !andb_true_iff,Nat.eqb_eq in E.
    destruct E as [[-> H] F]. exists x,xs. auto.
  - destruct v;try discriminate. eexists _,_;split;[reflexivity|split;[exact E|reflexivity]].
  - apply IHt,E.
Qed.
Definition project a b g (P : forall x, meaning a x -> safe (meaning b) (g x)) :=
  @unaryOp a b (Project g) (@Projection g _ _ P).
Definition coerce a b (P : forall x, meaning a x -> meaning b x) : unaryRule.
Proof.
  refine (@UOp a b (fun e => e) _ _);[|reflexivity].
  intros. eapply Relax;eauto.
Defined.
Definition decorate (t:ty) (rs:list request) : unaryRule.
Proof.
  refine (@UOp t t (Decorated rs) _ _);[|reflexivity]. intros. apply Activate;assumption.
Defined.
Definition memberRule t p := @unaryOp t Boolean (Member p) (@Membership _ _).
Definition relRule a b op c := @binaryOp a b Boolean (CompareBy op c) (@Structural _ _ _ _).
Definition nilArray t := Lit (Vector t) (Array []).
Definition pushArray t := MapTwo (@binaryOp t (Vector t) (Vector t) Cons (AddItem _)).
Definition itemRule t := @binaryOp (Vector t) Integer t Index (ReadItem _).
Definition recordTy t := match t with EmptyRecord | FieldOf _ _ _ => true | _ => false end.
Lemma is_record r y : recordTy r = true -> meaning r y -> exists xs, y = RecordData xs.
Proof.
  destruct r;try discriminate;intros _ Y.
  - exists [];exact Y.
  - destruct Y as [a [b [-> _]]]. eauto.
Qed.
Definition fieldRule (i:nat) (t r:ty) (H : recordTy r = true) : binaryRule.
Proof.
  refine (@binaryOp t r (FieldOf i t r) (PrependField i) _).
  apply RecordItem. intros x y X Y. destruct (is_record r y H Y) as [xs ->].
  exists x,xs;auto.
Defined.
Definition firstField v := match v with RecordData ((_,x)::_) => ok x | _ => stuck end.
Definition restFields v := match v with RecordData (_::xs) => ok (RecordData xs) | _ => stuck end.
Definition headRule (i:nat) (t r:ty) : unaryRule.
Proof.
  refine (@UOp (FieldOf i t r) t (Apply (Field i)) _ _);[|reflexivity].
  intros M K e E. eapply Prefix;[|apply SelectField].
  eapply Relax;[exact E| |auto].
  intros x [a [b [-> [H _]]]]. exists ((i,a)::b),a.
  cbn. rewrite Nat.eqb_refl. auto.
Defined.
Definition observeRule (t:ty) : unaryRule.
Proof.
  refine (@UOp t t Observed _ _);[|reflexivity]. intros. now apply Observe.
Defined.
Definition tailRule (i:nat) (t r:ty) : unaryRule.
Proof. refine (@project (FieldOf i t r) r restFields _). intros x [a [b [-> [_ H]]]]. exact H. Defined.
Definition exactValue t v (H : inhabits t v = true) : term :=
  @Witness t v (inhabits_ok t v H).
Definition injectRule rs (rules:nat -> list request) (H : familyOK rs = true) : unaryRule.
Proof.
  refine (@UOp Integer (FamilyOf rs) (EnterFamily rs (fun _ => true) rules) _ _).
  - intros. apply Inject;assumption.
  - reflexivity.
Defined.
Definition advanceRule rs (rules:nat -> list request) (minus:bool) (H : familyOK rs = true) : binaryRule.
Proof.
  refine (@BOp (FamilyOf rs) Integer (FamilyOf rs)
         (FamilyUpdate rs (fun _ => true) rules minus) _ _).
  - intros. eapply Update;eassumption.
  - reflexivity.
Defined.
Definition tagPayload : unary := Project (fun v =>
  match v with FamilyData _ z => ok (Int z) | _ => stuck end).
Definition stripRule (rs:list row) : unaryRule.
Proof.
  refine (@unaryOp (FamilyOf rs) Integer tagPayload _).
  apply Projection. intros v [i [z [-> _]]]. eexists;reflexivity.
Defined.
Definition textOfTag (rs:list row) (f : nat -> list nat) : unaryRule.
Proof.
  refine (@project (FamilyOf rs) Text (fun v => match v with
    | FamilyData i _ => if validLiteral (Str (f i)) then ok (Str (f i)) else fail PredicateFailed
    | _ => stuck end) _).
  intros v [i [z [-> _]]]. destruct (validLiteral _) eqn:E;
    [exact (literal_sound _ E)|exact Logic.I].
Defined.
Lemma listAt t xs : forallb (inhabits t) xs = true ->
  forall i, (0 <= i < Z.of_nat (List.length xs))%Z -> meaning t (nth (Z.to_nat i) xs Unit).
Proof.
  intros H i I. apply inhabits_ok. apply (proj1 (forallb_forall _ _) H).
  apply nth_In. lia.
Qed.
Definition checkedSeries t xs : option series :=
  match forallb (inhabits t) xs as b return forallb (inhabits t) xs = b -> option series with
  | true => fun H => Some (@Series t (Z.of_nat (List.length xs))
                    (fun i => nth (Z.to_nat i) xs Unit) (listAt t xs H))
  | false => fun _ => None end eq_refl.
Definition drawList (x:datum) xs i :=
  nth (i mod (S (List.length xs))) (x::xs) x.
Lemma drawList_ok t x xs : forallb (inhabits t) (x::xs) = true ->
  forall i, meaning t (drawList x xs i).
Proof.
  intros H i. apply inhabits_ok. apply (proj1 (forallb_forall _ _) H).
  unfold drawList. apply nth_In. apply Nat.mod_upper_bound. discriminate.
Qed.
Definition listLottery t xs :=
  match xs with
  | [] => None
  | x::tail => match forallb (inhabits t) (x::tail) as b return
      forallb (inhabits t) (x::tail) = b -> option term with
    | true => fun H => Some (@Lottery (x::tail) t (drawList x tail) (drawList_ok t x tail H))
    | false => fun _ => None end eq_refl end.
Definition assertValue t v :=
  match inhabits t v as b return inhabits t v = b -> option term with
  | true => fun E => Some (@exactValue t v E) | false => fun _ => None end eq_refl.
Definition finishValue t (check : datum -> option bool) (fixup : datum -> option datum) v :=
  match check v with
  | None => fail PredicateFailed
  | Some true => ok v
  | Some false => match fixup v with
    | None => fail CorrectionFailed
    | Some w => if inhabits t w then match check w with
      | Some true => ok w | _ => fail CorrectionFailed end else fail CorrectionFailed end end.
Definition finishRule (t:ty) (check:datum -> option bool) (fixup:datum -> option datum) : unaryRule.
Proof.
  refine (@project t t (finishValue t check fixup) _). intros v V.
  unfold finishValue. destruct (check v) as [[]|];[exact V| |exact Logic.I].
  destruct (fixup v) as [w|];[|exact Logic.I].
  destruct (inhabits t w) eqn:H;[|exact Logic.I].
  destruct (check w) as [[]|];try exact Logic.I. apply inhabits_ok;assumption.
Defined.
Definition randomRule (src dst:ty) (p:Sets.pred datum)
  (passes:forall x, p x = Some true -> meaning dst x)
  (g:nat -> datum) (samples:forall n, meaning dst (g n)) : unaryRule.
Proof.
  refine (@UOp src dst (RandomRepair p g) _ _);[|reflexivity].
  intros. eapply RandomCorrection;[eassumption|eauto|assumption].
Defined.
Definition randomSpan (src:ty) (s:spans) (H:(0 < sizeZ s)%Z) : unaryRule.
Proof.
  refine (@randomRule src (Finite s) (memberOf s) _ (fun n => Int (sampleZ s n)) _).
  - intros x E. split;[|exact E]. destruct x;try discriminate. eexists;reflexivity.
  - intro n. split;[eexists;reflexivity|]. unfold memberOf,containsZ. f_equal. apply sample_ok,H.
Defined.

(* A family origin is private to expression elaboration. Unrouted
   candidates have a tag but need not belong to any member yet. *)
Definition deferRule (rs:list row) : unaryRule.
Proof.
  refine (@coerce (FamilyOf rs) Unrouted _).
  intros v [i [z [-> _]]]. exists i,z;reflexivity.
Defined.
Definition startRule (i:nat) : unaryRule.
Proof.
  refine (@project Integer Unrouted (fun v => match v with
    | Int z => ok (FamilyData i z) | _ => stuck end) _).
  intros v [z ->]. exists i,z;reflexivity.
Defined.
Definition unwrapRule : unaryRule.
Proof.
  refine (@unaryOp Unrouted Integer tagPayload _).
  apply Projection. intros v [i [z ->]]. exists z;reflexivity.
Defined.
Definition routeRule rs (rules:nat -> list request) (H:familyOK rs = true) : unaryRule.
Proof.
  refine (@UOp Unrouted (FamilyOf rs) (RoutePending rs rules) _ _);[|reflexivity].
  intros. eapply RouteOrigin;assumption.
Defined.
Definition withOrigin op (first:bool) x y :=
  match (if first then (x,y) else (y,x)) with
  | (FamilyData i z,Int n) =>
    match (if first then calc op (I z) (I n) else calc op (I n) (I z)) with
    | ok (I w) => ok (FamilyData i w) | fail f => fail f | _ => fail CorrectionFailed end
  | _ => stuck end.
Lemma origin_result op (first:bool) i z n :
  safe (fun v => exists w, v = FamilyData i w)
    (if first then withOrigin op true (FamilyData i z) (Int n)
     else withOrigin op false (Int n) (FamilyData i z)).
Proof.
  destruct first;cbn [withOrigin];destruct (calc _ _ _) as [v| |];try exact Logic.I;
    destruct v;try exact Logic.I;eexists;reflexivity.
Qed.
Lemma origin_shape i (r:result datum) :
  safe (fun v => exists w, v = FamilyData i w) r -> safe Actions.pending r.
Proof. destruct r;auto. intros [z ->]. exists i,z;reflexivity. Qed.
Definition pendingRule (op:arith) (first:bool) : binaryRule.
Proof.
  refine (@binaryOp (if first then Unrouted else Integer) (if first then Integer else Unrouted)
          Unrouted (ComputeBy (withOrigin op first)) _).
  apply Computation. destruct first.
  - intros x y [i [z ->]] [n ->]. exact (@origin_shape i _ (origin_result op true i z n)).
  - intros x y [n ->] [i [z ->]]. exact (@origin_shape i _ (origin_result op false i z n)).
Defined.
