(* Draft 0.2 token fragments. IDs have already been interned. Main denotes
   the entry name. The lexer distinguishes adjacent and separated counts. *)
From Coq Require Import List ZArith Bool Lia.
Require Import Kakoi Bridge.
Import ListNotations Source Intervals.
Set Implicit Arguments.
Open Scope nat_scope.

Inductive token :=
| Ty | FamilyKw | IsKw | FnKw | Main | VarKw | LetKw | MutKw | ReturnKw | ForKw | InKw
| IfKw | ElseKw | IntKw | BoolKw | WhereKw | OddsKw | TrueKw | FalseKw
| Id (i : nat) | Digits (n : nat)
| Lp | Rp | Lb | Rb | Lc | Rc | Semi | Colon | Bar | Dot | Dots | At
| Assign | PlusEq | MinusEq | EqEq | Dash | LtSign | GtSign
| PolicyArrow | ResultArrow | Under | Over | EvolveKw
| StrictKw | WrapKw | ClampKw | BounceKw | RespawnKw | WritesKw
| Question | Counted (n : nat).

Definition tokens := list token.
Definition parser A := tokens -> option (A * tokens).
Definition signed : parser Z := fun ts =>
  match ts with
  | Digits n :: rest => Some (Z.of_nat n, rest)
  | Dash :: Digits n :: rest => Some (Z.opp (Z.of_nat n), rest)
  | _ => None end.

Definition intervalHead : parser (nat * Z * Z) := fun ts =>
  match ts with
  | Ty :: Id i :: IsKw :: IntKw :: Lb :: a =>
    match signed a with
    | Some (l, Dots :: b) =>
      match signed b with
      | Some (h, Rb :: rest) => Some ((i,l,h),rest)
      | _ => None end
    | _ => None end
  | _ => None end.

(* Attributes follow the policy. Only the declaration consumes ';'. *)
Definition finishType p ts : option ((mode * option nat) * tokens) :=
  match ts with
  | Semi :: rest => Some ((p,None),rest)
  | At :: WritesKw :: Lp :: Digits n :: Rp :: Semi :: rest => Some ((p,Some n),rest)
  | _ => None end.
Definition shortPolicy : parser (mode * option nat) := fun ts =>
  match ts with
  | PolicyArrow :: StrictKw :: rest => finishType Require rest
  | PolicyArrow :: WrapKw :: rest => finishType Wrap rest
  | PolicyArrow :: ClampKw :: rest => finishType Clamp rest
  | PolicyArrow :: BounceKw :: rest => finishType Bounce rest
  | PolicyArrow :: RespawnKw :: Lp :: a =>
    match signed a with
    | Some (k, Rp :: rest) => finishType (Respawn k) rest
    | _ => None end
  | _ => finishType Require ts end.

Inductive edit := SetTo (n : nat) | Increase (n : nat) | Decrease (n : nat).
Definition emit x e :=
  match e with
  | SetTo n => [Id x; Assign; Digits n; Semi]
  | Increase n => [Id x; PlusEq; Digits n; Semi]
  | Decrease n => [Id x; MinusEq; Digits n; Semi] end.
Definition readEdit x : parser edit := fun ts =>
  match ts with
  | Id y :: op :: Digits n :: Semi :: rest =>
    if Nat.eqb x y then
      match op with
      | Assign => Some (SetTo n,rest)
      | PlusEq => Some (Increase n,rest)
      | MinusEq => Some (Decrease n,rest)
      | _ => None end
    else None
  | _ => None end.

Theorem edit_exact x ts e rest :
  readEdit x ts = Some (e,rest) <-> ts = emit x e ++ rest.
Proof.
  split.
  - destruct ts as [|a ts]; [discriminate|].
    destruct a; try discriminate. rename i into y.
    destruct ts as [|op [|n ts]]; try discriminate.
    destruct n; try discriminate.
    destruct ts as [|s more]; [discriminate|].
    destruct s; try discriminate. cbn. destruct (Nat.eqb x y) eqn:E; [|discriminate].
    apply Nat.eqb_eq in E. subst. destruct op; inversion 1; reflexivity.
  - intros ->. destruct e; cbn; rewrite Nat.eqb_refl; reflexivity.
Qed.

Definition lowerEdit x e : assignment :=
  (x, match e with
      | SetTo n => Num (Z.of_nat n)
      | Increase n => Plus (Var x) (Num (Z.of_nat n))
      | Decrease n => Minus (Var x) (Num (Z.of_nat n)) end).

(* The loop fragment has an unused, non-shadowing binder and a one-edit
   body. Its domain is the declared interval, with no lifetime effects. *)
Definition readChunk t x count : parser (list edit) := fun ts =>
  match ts with
  | ForKw :: Lp :: Id i :: InKw :: Id u :: Rp :: Lc :: body =>
    if negb (Nat.eqb i x) && Nat.eqb t u then
      match readEdit x body with
      | Some (e, Rc :: rest) => Some (repeat e count,rest)
      | _ => None end
    else None
  | _ => match readEdit x ts with
         | Some (e,rest) => Some ([e],rest)
         | None => None end end.

Fixpoint readBody fuel t x count ts : option (list edit) :=
  match fuel with
  | 0 => None
  | S k => match ts with
    | [Rc] | [ReturnKw; Semi; Rc] => Some []
    | _ => match readChunk t x count ts with
      | Some (es,rest) => option_map (app es) (readBody k t x count rest)
      | None => None end end end.

Record program := Program {
  decl : slot ; addr : nat ; initial : Z ; quota : option nat ; edits : list edit
}.
Definition parseProgram (ts : tokens) :=
  match intervalHead ts with
  | Some ((t,l,h),a) =>
    match shortPolicy a with
    | Some ((p,q), FnKw :: Main :: Lp :: Rp :: Lc ::
               LetKw :: MutKw :: Id x :: Colon :: Id u :: Assign :: b) =>
      if Nat.eqb t u then
        match signed b with
        | Some (v,Semi :: body) =>
          option_map (Program (Slot (Some t) l h p true) x v q)
            (readBody (S (length body)) t x (Z.to_nat (h-l+1)) body)
        | _ => None end
      else None
    | _ => None end
  | _ => None end.

Definition layoutOf p : layout := fun _ => decl p.
Definition seed p : memory := fun _ => low (decl p).
Definition code p := (addr p, Num (initial p)) :: map (lowerEdit (addr p)) (edits p).
Definition validSlot d :=
  (low d <=? high d)%Z &&
  match modeOf d with
  | Respawn z => ((low d <=? z) && (z <=? high d))%Z
  | _ => true end.
Definition enough p :=
  match quota p with Some n => length (edits p) <=? n | None => true end.
Definition validate p := validSlot (decl p) && check (layoutOf p) (code p) && enough p.
Definition compileTokens ts :=
  match parseProgram ts with
  | Some p => if validate p then Some p else None
  | None => None end.

Lemma slot_legal d : validSlot d = true -> legal d.
Proof.
  unfold validSlot, legal. rewrite andb_true_iff, Z.leb_le.
  destruct (modeOf d); try tauto.
  rewrite andb_true_iff, !Z.leb_le. unfold within. tauto.
Qed.

Lemma validated ts p : compileTokens ts = Some p -> validate p = true.
Proof.
  unfold compileTokens. destruct (parseProgram ts) as [q|]; [|discriminate].
  destruct (validate q) eqn:H; inversion 1; subst. exact H.
Qed.

(* The first instruction initializes the only visible cell. All other
   addresses are unreachable padding in the total memory model. *)
Theorem prepared ts p : compileTokens ts = Some p ->
  organized (layoutOf p) /\ invariant (layoutOf p) (seed p) /\
  check (layoutOf p) (code p) = true.
Proof.
  intro E. pose proof (validated ts E) as H. unfold validate in H.
  rewrite !andb_true_iff in H. destruct H as [[D C] _].
  apply slot_legal in D. split.
  - split; [intro; exact D|intros; repeat split; reflexivity].
  - split; [|exact C]. intro x. unfold layoutOf, seed, within. split; [lia|exact (proj1 D)].
Qed.

Theorem prefix_from_tokens ts p xs ys :
  compileTokens ts = Some p -> code p = xs ++ ys ->
  exists m, run (layoutOf p) (seed p) xs = Some m /\ invariant (layoutOf p) m.
Proof.
  intros H E. destruct (prepared ts H) as [O [V C]]. rewrite E in C.
  eapply prefix_safe; eauto.
Qed.

Theorem tokens_to_machine ts p q :
  compileTokens ts = Some p ->
  sourceReach (step (layoutOf p)) (seed p,code p) q -> ~ bad (layoutOf p) q.
Proof.
  intro H. destruct (prepared ts H) as [O [V C]]. apply checker_to_machine; auto.
Qed.

Definition finalValue ts :=
  match compileTokens ts with
  | Some p => option_map (fun m => m (addr p)) (run (layoutOf p) (seed p) (code p))
  | None => None end.
Corollary stored_in_range ts p : compileTokens ts = Some p ->
  exists z, finalValue ts = Some z /\ within (low (decl p)) (high (decl p)) z.
Proof.
  intro H. destruct (prepared ts H) as [O [V C]].
  destruct (source_safety _ O V C) as [m [R I]].
  unfold finalValue. rewrite H,R. exists (m (addr p)). split; [reflexivity|apply I].
Qed.

(* One private write identity per cell in this fragment. Initialization
   precedes the metered tail. Each replacement must pay before commit. *)
Fixpoint metered (g : layout) x (m : memory) (b : bank) (es : list edit)
    : option (memory * bank) :=
  match es with
  | [] => Some (m,b)
  | e::rest =>
    match execute g m (lowerEdit x e), charge [x] b with
    | Some next,Some paid => metered g x next paid rest
    | _,_ => None end end.

Lemma metered_agrees g x es m b out :
  length es <= b x ->
  run g m (map (lowerEdit x) es) = Some out ->
  exists b', metered g x m b es = Some (out,b') /\
    b x = length es + b' x /\ forall i, i <> x -> b i = b' i.
Proof.
  revert m b. induction es as [|e es IH]; intros m b N R.
  - cbn in R. inversion R; subst. exists b. auto.
  - cbn [length] in N. cbn [map run] in R. cbn [metered].
    destruct (execute g m (lowerEdit x e)) as [m'|] eqn:E; [|discriminate].
    assert (C : charge [x] b = Some (debit [x] b)).
    { unfold charge, affordable. cbn [forallb].
      assert (P : (0 <? b x) = true) by (apply Nat.ltb_lt; lia).
      now rewrite P. }
    rewrite C. pose proof (charge_exact _ _ C) as D.
    assert (B : b x = S (debit [x] b x)) by (apply (proj1 (D x)); now left).
    destruct (IH m' (debit [x] b) ltac:(lia) R) as [b' [M [L U]]].
    exists b'. split; [assumption|]. split; [cbn [length]; lia|].
    intros i F. rewrite <- (U i F). apply (proj2 (D i)). cbn. intuition.
Qed.

Theorem quota_prefix ts p n xs ys b :
  compileTokens ts = Some p -> quota p = Some n -> edits p = xs ++ ys ->
  b (addr p) = n ->
  exists start out b',
    execute (layoutOf p) (seed p) (addr p,Num (initial p)) = Some start /\
    metered (layoutOf p) (addr p) start b xs = Some (out,b') /\
    invariant (layoutOf p) out /\
    n = length xs + b' (addr p) /\ forall i, i <> addr p -> b i = b' i.
Proof.
  intros H Q E B. pose proof (validated ts H) as V.
  apply andb_true_iff in V as [_ N]. unfold enough in N.
  rewrite Q,E,length_app in N. apply Nat.leb_le in N.
  assert (C : code p = ((addr p,Num (initial p)) :: map (lowerEdit (addr p)) xs)
                      ++ map (lowerEdit (addr p)) ys).
  { unfold code. rewrite E,map_app. reflexivity. }
  destruct (prefix_from_tokens ts _ _ H C) as [out [R I]].
  cbn [run] in R. destruct (execute _ _ _) as [start|] eqn:A; [|discriminate].
  destruct (metered_agrees (layoutOf p) (addr p) xs start b ltac:(lia) R)
    as [b' [M [L U]]].
  exists start,out,b'. split; [reflexivity|]. split; [exact M|].
  split; [exact I|]. split; [lia|exact U].
Qed.
