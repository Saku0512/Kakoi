(* Derive a register schema and a flow certificate from a source file.
   The declaration fragment supports scalar literals, named interval and
   length and pattern constraints, immutable and mutable locals, integer
   updates and output. *)
From Coq Require Import List Bool String ZArith Arith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language
  Scheduling Integration Refinements Scanning.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition test := datum -> bool.
Inductive target :=
| Plain (p : test)
| Whole
| Bounded (d : Source.slot).
Definition acceptsValue ty : test :=
  match ty with
  | Plain p => p
  | Whole => fun v => match v with Int _ => true | _ => false end
  | Bounded d => fun v =>
      match v with
      | Int z => (Source.low d <=? z)%Z && (z <=? Source.high d)%Z
      | _ => false end end.
Definition builtin (s : string) : option target :=
  match s with
  | "int" => Some Whole
  | "bool" => Some (Plain (fun v => match v with Truth _ => true | _ => false end))
  | "float" => Some (Plain (fun v => match v with Float _ => validLiteral v | _ => false end))
  | "char" => Some (Plain (fun v => match v with Rune _ => validLiteral v | _ => false end))
  | "string" => Some (Plain (fun v => match v with Str _ => validLiteral v | _ => false end))
  | _ => None end.

(* Bounds count decoded scalars. Neither bytes nor grapheme clusters are used. *)
Definition textLength lo hi : test := fun v =>
  match v with
  | Str cs => let n := Z.of_nat (List.length cs) in
    validLiteral v && ((lo <=? n) && (n <=? hi))%Z
  | _ => false end.
Theorem length_exact lo hi cs : textLength lo hi (Str cs) = true <->
  validLiteral (Str cs) = true /\ (lo <= Z.of_nat (List.length cs) <= hi)%Z.
Proof. unfold textLength. rewrite !andb_true_iff,!Z.leb_le. tauto. Qed.
Definition acceptPattern r : test := fun v =>
  match v with Str cs => validLiteral v && Pattern.matches r cs | _ => false end.
Definition aliases := list (string * target).
Definition findType (ds : aliases) x :=
  match builtin x with
  | Some t => Some t
  | None => option_map snd (find (fun p => String.eqb x (fst p)) ds) end.
Definition fresh (ds : aliases) x :=
  negb (String.eqb x "print" || String.eqb x "main" ||
        existsb (fun p => String.eqb x (fst p)) ds).
Definition signed ts :=
  match ts with
  | Constant (Int z)::rest => Some (z,rest)
  | Mark "-"::Constant (Int z)::rest => Some ((-z)%Z,rest)
  | _ => None end.
Definition bounds ts :=
  match signed ts with
  | Some (a,Mark ".."::tail) =>
    match signed tail with
    | Some (b,Mark "]"::rest) => if (a <=? b)%Z then Some (a,b,rest) else None
    | _ => None end
  | _ => None end.
Definition readPolicy ts :=
  match ts with
  | Mark ";"::rest | Mark "=>"::Name "strict"::Mark ";"::rest => Some (Source.Require,rest)
  | Mark "=>"::Name "wrap"::Mark ";"::rest => Some (Source.Wrap,rest)
  | Mark "=>"::Name "clamp"::Mark ";"::rest => Some (Source.Clamp,rest)
  | Mark "=>"::Name "bounce"::Mark ";"::rest => Some (Source.Bounce,rest)
  | _ => None end.
Definition readTarget ts :=
  match ts with
  | Name "int"::Mark "["::more =>
    match bounds more with
    | Some (lo,hi,tail) =>
      option_map (fun p => (Bounded (Source.Slot None lo hi (fst p) true),snd p))
                 (readPolicy tail)
    | _ => None end
  | Name "string"::Mark "["::Name "len"::Mark ":"::more =>
    match bounds more with
    | Some (lo,hi,Mark ";"::tail) =>
      if (0 <=? lo)%Z then Some (Plain (textLength lo hi),tail) else None
    | _ => match more with
      | Constant (Int n)::Mark "]"::Mark ";"::tail => Some (Plain (textLength n n),tail)
      | _ => None end end
  | Name "string"::Mark "["::Name "pattern"::Mark ":"::Reg r::Mark "]"::Mark ";"::rest =>
    Some (Plain (acceptPattern r),rest)
  | _ => None end.
Fixpoint header fuel (ds : aliases) (xs : list lexeme) :=
  match fuel with
  | 0 => None
  | S n =>
    match xs with
    | Name "type"::Name x::Name "is"::more =>
      if fresh ds x then match readTarget more with
      | Some (ty,rest) => header n ((x,ty)::ds) rest
      | _ => None end else None
    | Name "fn"::Name "main"::Mark "("::Mark ")"::Mark "{"::rest => Some (ds,rest)
    | _ => None end end.

Record slot := Slot { spelling : string ; writable : bool ; destination : target }.
Definition layout := list slot.
Definition position (d : layout) x :=
  option_map fst (find (fun p => String.eqb x (spelling (snd p)))
                         (List.combine (seq 0 (List.length d)) d)).
Definition permitted (d : layout) i :=
  match nth_error d i with Some x => writable x | _ => false end.
Definition validates (d : layout) i v :=
  match nth_error d i with Some x => acceptsValue (destination x) v | _ => false end.
Definition schemaOf d := Decls (fun i v => validates d i v = true) (permitted d).
Inductive command :=
| Init (x : slot) (v : datum) | Update (x : string) (v : datum)
| Offset (x : string) (sub : bool) (n : Z) | Display (xs : list string).
Definition atom t :=
  match t with
  | Constant v => Some v | Name "true" => Some (Truth true)
  | Name "false" => Some (Truth false) | _ => None end.
Definition literalInput (ts : list lexeme) :=
  match ts with
  | Mark "-"::Constant (Int z)::Mark ";"::tail => Some (Int (-z),tail)
  | a::Mark ";"::tail => option_map (fun v => (v,tail)) (atom a)
  | _ => None end.
Fixpoint argumentsOf (ts : list lexeme) :=
  match ts with
  | Name x::Mark ")"::Mark ";"::more => Some ([x],more)
  | Name x::Mark ","::more =>
    option_map (fun p => (x::fst p,snd p)) (argumentsOf more)
  | _ => None end.
Fixpoint commands ds fuel (ts : list lexeme) : option (list command) :=
  match fuel with
  | 0 => None
  | S n =>
    let next := fun c tail => option_map (cons c) (commands ds n tail) in
    match ts with
    | [Mark "}"] | [Name "return";Mark ";";Mark "}"] => Some []
    | Name "let"::Name "mut"::Name x::Mark ":"::Name t::Mark "="::rhs =>
      match findType ds t,literalInput rhs with
      | Some f,Some (v,rest) => next (Init (Slot x true f) v) rest
      | _,_ => None end
    | Name "let"::Name x::Mark ":"::Name t::Mark "="::rhs =>
      match findType ds t,literalInput rhs with
      | Some f,Some (v,rest) => next (Init (Slot x false f) v) rest
      | _,_ => None end
    | Name x::Mark "="::rhs =>
        match literalInput rhs with Some (v,rest) => next (Update x v) rest | _ => None end
    | Name x::Mark ("+=" as op)::rhs | Name x::Mark ("-=" as op)::rhs =>
        match literalInput rhs with
        | Some (Int z,rest) =>
          next (Offset x (String.eqb op "-=") z) rest
        | _ => None end
    | Name "print"::Mark "("::Mark ")"::Mark ";"::rest => next (Display []) rest
    | Name "print"::Mark "("::rest =>
        match argumentsOf rest with Some (xs,more) => next (Display xs) more | _ => None end
    | _ => None end end.
Fixpoint slots code :=
  match code with [] => [] | Init s _::rest => s::slots rest | _::rest => slots rest end.
Definition seen (is : list nat) i := existsb (Nat.eqb i) is.
Definition ready d is : context := fun m => forall i,
  if seen is i then exists p, m i = Occupied p /\ fits (declared (schemaOf d) i) p
  else m i = Vacant.
Lemma start_ready d : forall m, entry [] m -> ready d [] m.
Proof.
  intros m [vs [T ->]] i. inversion T;subst. unfold bindArgs.
  destruct i;reflexivity.
Qed.
Lemma ready_after d is i : forall m,
  put (ready d is) i (declared (schemaOf d) i) m -> ready d (i::is) m.
Proof.
  intros m [old [p [R [V ->]]]] j. unfold update. specialize (R j).
  unfold seen. cbn [existsb].
  destruct (Nat.eq_dec j i); [subst;rewrite Nat.eqb_refl;cbn; eauto|].
  rewrite (proj2 (Nat.eqb_neq _ _) n). exact R.
Qed.
Lemma write_allowed d is i : (negb (seen is i) || permitted d i) = true ->
  canPut (schemaOf d) i (ready d is).
Proof.
  intros A m R. specialize (R i). destruct (seen is i).
  - destruct R as [p [E V]]. split; [congruence|right;exact A].
  - split;[congruence|auto].
Qed.
Fixpoint readsOf d is xs :=
  match xs with
  | [] => Some NoArgs
  | x::rest =>
    match position d x with
    | Some i => if seen is i then option_map (More (ReadVar i)) (readsOf d is rest) else None
    | _ => None end end.
Lemma reads_typed M d is xs es : readsOf d is xs = Some es ->
  exists ts, typedArgs M (ready d is) es ts (ready d is).
Proof.
  revert es. induction xs as [|x xs IH]; cbn [readsOf];intros es H.
  - inversion H;subst. exists [];constructor.
  - destruct (position d x) as [i|] eqn:P;[|discriminate].
    destruct (seen is i) eqn:S;[|discriminate].
    destruct (readsOf d is xs) eqn:F;inversion H;subst.
    destruct (IH _ eq_refl) as [ts T]. exists (declared (schemaOf d) i::ts).
    econstructor;[apply Lookup|exact T]. intros m R. specialize (R i).
    now rewrite S in R.
Qed.
(* Straight-line code without calls or lifetime attributes has exact
   integer facts. A strict update can be folded only after checking it.
   Correcting destinations keep their read and arithmetic in the machine. *)
Definition facts := nat -> option Z.
Definition rememberInt (env : facts) i v : facts :=
  update env i (match v with Int z => Some z | _ => None end).
Definition normalize ty v :=
  match ty,v with
  | Bounded b,Int z => option_map Int (Source.adjust b z)
  | _,_ => Some v end.
Definition checkedLiteral ty v :=
  match normalize ty v with
  | Some y => if acceptsValue ty y then Some y else None
  | None => None end.
Lemma literal_member ty x v :
  checkedLiteral ty x = Some v -> acceptsValue ty v = true.
Proof.
  unfold checkedLiteral. destruct (normalize _ _) as [y|];[|discriminate].
  destruct (acceptsValue ty y) eqn:E; inversion 1;subst;auto.
Qed.
Definition stepInt (sub : bool) z n := if sub then (z-n)%Z else (z+n)%Z.
Definition operation (sub : bool) := NumOp (if sub then Sub else Add).
Definition arithmetic i sub n :=
  Combine (operation sub) (ReadVar i) (Literal (Int n)).
Definition correction b v :=
  match v with Int z => option_map Int (Source.adjust b z) | _ => None end.
Definition corrected b e :=
  Apply (Finalize (integerRange (Source.low b) (Source.high b)) (Some (correction b))) e.
Definition emitOffset ty i sub n v :=
  let e := arithmetic i sub n in
  match ty with
  | Bounded b => match Source.modeOf b with
    | Source.Require => Literal v | _ => corrected b e end
  | Whole => e
  | Plain _ => Literal v end.
Definition numeric ty := match ty with Plain _ => false | _ => true end.
Definition checkOffset ty i (env : facts) sub n :=
  if numeric ty then match env i with
  | Some z => option_map (fun v => (emitOffset ty i sub n v,v))
                         (checkedLiteral ty (Int (stepInt sub z n)))
  | _ => None end else None.

Lemma arithmetic_typed M K i sub n : holdsAt K i ints ->
  typed M K (arithmetic i sub n) ints K.
Proof.
  intro H. eapply Infix with (A:=ints) (B:=ints).
  - apply Lookup;exact H.
  - apply Value. eexists;reflexivity.
  - apply IntArith.
Qed.
Definition domainOf ty : sort := fun v => acceptsValue ty v = true.
Lemma correction_typed M K b e : typed M K e ints K ->
  typed M K (corrected b e) (domainOf (Bounded b)) K.
Proof.
  intro E. eapply Relax with (A:=boundedInt (Source.low b) (Source.high b)) (J:=K).
  - eapply Prefix; [exact E|]. apply Correction.
    intros x y [z ->] _ H. unfold correction in H.
    destruct (Source.adjust b z);inversion H. eexists;reflexivity.
  - intros v [[z ->] V]. unfold integerRange in V. now injection V.
  - auto.
Qed.
Lemma integer_cell ty K i : numeric ty = true -> holdsAt K i (domainOf ty) ->
  holdsAt K i ints.
Proof.
  intros N H m W. destruct (H m W) as [p [P V]]. exists p. split;[assumption|].
  unfold fits,domainOf in *. destruct ty;[discriminate| |];
    destruct (content p); try discriminate; eexists;reflexivity.
Qed.
Theorem offset_typed M ty K i env sub n e v :
  holdsAt K i (domainOf ty) ->
  checkOffset ty i env sub n = Some (e,v) ->
  typed M K e (domainOf ty) K /\ transfers e = [] /\ domainOf ty v.
Proof.
  unfold checkOffset. intros H.
  destruct (numeric ty) eqn:N;[|discriminate]. destruct (env i) as [z|];[|discriminate].
  destruct (checkedLiteral _ _) as [y|] eqn:L;inversion 1;subst.
  pose proof (literal_member _ _ L) as V.
  pose proof (arithmetic_typed M sub n (@integer_cell ty K i N H)) as A.
  destruct ty as [p| |b]; [discriminate| |].
  - split.
    + eapply Relax;[exact A|intros w [q ->];reflexivity|auto].
    + split;[reflexivity|exact V].
  - unfold emitOffset. destruct (Source.modeOf b).
    all: split;[first [apply Value;exact V|apply correction_typed;exact A]|split;[reflexivity|exact V]].
Qed.

(* Interpret the pure write candidate with the very same arithmetic and
   finalization functions the machine uses. *)
Fixpoint evalCandidate (env : facts) e : result datum :=
  match e with
  | Literal v => ok v
  | ReadVar i => match env i with Some z => ok (Int z) | None => stuck end
  | Combine op a b => bind (evalCandidate env a) (fun x =>
                      bind (evalCandidate env b) (pairEval op x))
  | Apply op a => bind (evalCandidate env a) (unaryEval op)
  | _ => stuck end.
Lemma arithmetic_value env i sub n z : env i = Some z ->
  evalCandidate env (arithmetic i sub n) = ok (Int (stepInt sub z n)).
Proof.
  intro E. unfold arithmetic. cbn [evalCandidate]. rewrite E. destruct sub;reflexivity.
Qed.
Lemma corrected_value env b a z v :
  evalCandidate env a = ok (Int z) ->
  checkedLiteral (Bounded b) (Int z) = Some v ->
  evalCandidate env (corrected b a) = ok v.
Proof.
  intros A V. unfold corrected. cbn [evalCandidate]. rewrite A.
  unfold checkedLiteral, normalize in V.
  cbn [bind unaryEval]. unfold finalize,integerRange,correction.
  destruct ((Source.low b <=? z)%Z && (z <=? Source.high b)%Z) eqn:C.
  - unfold Source.adjust in V. rewrite C in V. cbn [option_map acceptsValue] in V.
    rewrite C in V. congruence.
  - destruct (Source.adjust b z);cbn [option_map acceptsValue] in *;[|discriminate].
    destruct (_ && _) eqn:F;inversion V;subst;reflexivity.
Qed.
Theorem offset_agrees ty i env sub n e v :
  checkOffset ty i env sub n = Some (e,v) ->
  evalCandidate env e = ok v /\
  exists z, env i = Some z /\ checkedLiteral ty (Int (stepInt sub z n)) = Some v.
Proof.
  unfold checkOffset. destruct (numeric ty) eqn:N;[|discriminate].
  destruct (env i) as [z|] eqn:E;[|discriminate].
  destruct (checkedLiteral _ _) eqn:V;inversion 1;subst.
  split;[|exists z;auto].
  pose proof (@arithmetic_value env i sub n z E) as A.
  destruct ty as [p| |b];[discriminate| |].
  - inversion V;subst;exact A.
  - unfold emitOffset. destruct (Source.modeOf b);try reflexivity;
      eapply corrected_value;eauto.
Qed.

Inductive writeKind := SetValue (v : datum) | ShiftBy (sub : bool) (n : Z).
Definition prepare ty i env rhs :=
  match rhs with
  | SetValue x => option_map (fun v => (Literal v,v)) (checkedLiteral ty x)
  | ShiftBy sub n => checkOffset ty i env sub n end.
Definition storeAt d is env x (init : bool) rhs :=
  match position d x with
  | Some i =>
    if (if init then negb (seen is i) else seen is i && permitted d i) &&
       (match rhs with SetValue _ => true | _ => seen is i end)
    then match nth_error d i with
    | Some s => option_map (fun p => (i,fst p,snd p)) (prepare (destination s) i env rhs)
    | _ => None end else None
  | _ => None end.
Lemma store_sound M d is env x init rhs i e v :
  storeAt d is env x init rhs = Some (i,e,v) ->
  typed M (ready d is) e (declared (schemaOf d) i) (ready d is) /\
  transfers e = [] /\ canPut (schemaOf d) i (ready d is) /\
  declared (schemaOf d) i v.
Proof.
  unfold storeAt. destruct (position d x) as [j|]; [|discriminate].
  destruct (_ && _) eqn:A;[|discriminate].
  destruct (nth_error d j) as [s|] eqn:S;[|discriminate].
  destruct (prepare _ _ _ _) as [[a y]|] eqn:B;inversion 1;subst.
  apply andb_true_iff in A as [P R].
  assert (W : canPut (schemaOf d) i (ready d is)).
  { apply write_allowed. destruct init;destruct (seen is i);cbn in *;auto;discriminate. }
  assert (D : declared (schemaOf d) i = domainOf (destination s)).
  { unfold schemaOf,declared,validates. rewrite S. reflexivity. }
  rewrite D. destruct rhs as [z|sub n].
  - cbn [prepare] in B. destruct (checkedLiteral _ _) eqn:C; inversion B;subst.
    pose proof (literal_member _ _ C) as V.
    split;[apply Value;exact V|]. split; [reflexivity|split;assumption].
  - assert (L : holdsAt (ready d is) i (domainOf (destination s))).
    { rewrite <- D. intros m T. specialize (T i). now rewrite R in T. }
    destruct (offset_typed M _ sub n L B) as [T [U V]].
    split;[exact T|auto].
Qed.

Fixpoint lowerBody d is env (code : list command) : option statement :=
  let write := fun x init rhs (next : list nat -> facts -> option statement) =>
    match storeAt d is env x init rhs with
    | Some (i,e,v) => option_map (Sequence (Put i e)) (next (i::is) (rememberInt env i v))
    | _ => None end in
  match code with
  | [] => Some (Result (Literal Unit))
  | Init x v::tail => write (spelling x) true (SetValue v) (fun js t => lowerBody d js t tail)
  | Update x v::tail => write x false (SetValue v) (fun js t => lowerBody d js t tail)
  | Offset x sub n::tail => write x false (ShiftBy sub n) (fun js t => lowerBody d js t tail)
  | Display xs::tail =>
    if match position d "print" with Some i => seen is i | _ => false end then None
    else match readsOf d is xs with
    | Some es => option_map (Sequence (Print es)) (lowerBody d is env tail)
    | _ => None end end.
Lemma checked_store M d is env x init rhs i e v st :
  storeAt d is env x init rhs = Some (i,e,v) ->
  flow M (schemaOf d) void (ready d (i::is)) st None ->
  flow M (schemaOf d) void (ready d is) (Sequence (Put i e) st) None.
Proof.
  intros E T. destruct (store_sound M d is env x init rhs E) as [V [U [P _]]].
  eapply Chain; [|exact T]. eapply Join; [|apply ready_after].
  apply Assign; [exact V|exact P|rewrite U;tauto].
Qed.
Theorem body_checked M d code is env st : lowerBody d is env code = Some st ->
  flow M (schemaOf d) void (ready d is) st None.
Proof.
  revert is env st. induction code as [|c tail IH]; intros is env st H.
  - inversion H;subst. eapply Exit,Value. reflexivity.
  - destruct c as [x v|x v|x sub n|xs]; cbn [lowerBody] in H.
    1-3: destruct (storeAt _ _ _ _ _ _) as [[[i e] y]|] eqn:E;[|discriminate];
      destruct (lowerBody _ _ _ _) eqn:F;inversion H;subst;
      eapply checked_store;[exact E|eapply IH;exact F].
    destruct (match position d "print" with Some i => seen is i | _ => false end);
        [discriminate|].
    destruct (readsOf d is xs) eqn:E;[|discriminate].
    destruct (lowerBody _ _ _ _) eqn:F;inversion H;subst.
    destruct (reads_typed M d is xs E) as [ts T].
    eapply Chain; [eapply Output;exact T|eapply IH;exact F].
Qed.
Definition entryPoint d st := Function 0 [] void (schemaOf d) (Sequence Skip st).
Definition construct code :=
  let d := slots code in option_map (entryPoint d) (lowerBody d [] (fun _ => None) code).
Theorem constructed code f : construct code = Some f ->
  wellFormed [f] /\ address [f] 0 = 0 /\ inputs f = [] /\ output f = void.
Proof.
  unfold construct. cbv zeta. destruct (lowerBody _ _ _ _) eqn:E;inversion 1;subst.
  split; [|repeat split;reflexivity]. split.
  - repeat constructor;cbn;tauto.
  - intros g [<-|[]]. split.
    + intros [|i] A L;discriminate.
    + eapply Chain; [|eapply body_checked;exact E].
      eapply Join;[apply Empty|apply start_ready].
Qed.
Definition assemble ts :=
  match header (S (List.length ts)) [] ts with
  | Some (ds,rest) =>
    match commands ds (List.length rest) rest with
    | Some code => construct code
    | _ => None end
  | _ => None end.
Definition loadSource depth source :=
  match recognizeFile depth source with Some ts => assemble ts | None => None end.
Theorem checked_source depth source f : loadSource depth source = Some f ->
  (exists ts, recognized source ts /\ assemble ts = Some f) /\
  wellFormed [f] /\
  forall w delays, let a := timed [f] 0 w delays in
    invariant (compile [f]) void (pc a) /\ pc a <> Stuck /\
    (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Proof.
  unfold loadSource. destruct (recognizeFile depth source) as [ts|] eqn:R;[|discriminate].
  intro H. split;[exists ts;split;[eapply recognized_file;eauto|exact H]|].
  unfold assemble in H. destruct (header _ _ _) as [[ds rest]|];[|discriminate].
  destruct (commands _ _ _) eqn:E;[|discriminate].
  destruct (constructed _ H) as [T [A [I O]]]. split;[assumption|].
  intros w delays. assert (N : nth_error [f] (address [f] 0) = Some f) by (now rewrite A).
  pose proof (@timed_safety [f] 0 f w delays T N I) as V. now rewrite O in V.
Qed.

Definition typeCheck depth source :=
  match loadSource depth source with Some _ => true | None => false end.
Definition fileSafe depth source :=
  exists f, loadSource depth source = Some f /\
    wellFormed [f] /\
    forall w delays, let a := timed [f] 0 w delays in
      invariant (compile [f]) void (pc a) /\ pc a <> Stuck /\
      (forall v, pc a = Finished v -> content v = Unit) /\ extends w (shared a).
Theorem typecheck_sound depth source :
  typeCheck depth source = true -> fileSafe depth source.
Proof.
  unfold typeCheck. destruct (loadSource depth source) as [f|] eqn:L; [|discriminate].
  intros _. exists f. split;[exact L|].
  exact (proj2 (checked_source depth source L)).
Qed.

Definition mixed :=
"type Code is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];
 type Hour is int[0..23];
 fn main() {
   let code: Code = ""ABC-0512"";
   let mut hour: Hour = 9;
   let rate: float = 0.5;
   let active: bool = true;
   hour = 10;
   print(code, hour, rate, active);
 }".
Definition runFile source :=
  match loadSource 120 source with
  | Some f => let a := execute [f] 0 blankWorld 60 in Some (answer a,transcript (shared a))
  | _ => None end.
Example mixed_output : runFile mixed =
  Some (Some Unit, [[Str [65;66;67;45;48;53;49;50];Int 10;
    Float (SpecFloat.S754_finite false (Z.to_pos (2^52)) (-53));Truth true]]).
Proof. vm_compute. reflexivity. Qed.
Example bad_pattern_value : loadSource 120
  "type Code is string[pattern:/[A-Z]+/];fn main(){let c:Code=""Ab"";}" = None.
Proof. vm_compute. reflexivity. Qed.
Example immutable : loadSource 120 "fn main(){let a:int=0;a=1;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example before_initialization : loadSource 120 "fn main(){print(a);let mut a:int=0;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example duplicate_name : loadSource 120 "fn main(){let mut x:int=0;let x:int=3;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example outside : loadSource 120 "type T is int[0..2];fn main(){let mut x:T=0;x=3;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example wrong_base : loadSource 120 "fn main(){let mut n:int=1;n=1.0;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example hidden_print : loadSource 120 "fn main(){let print:int=2;print(print);}" = None.
Proof. vm_compute. reflexivity. Qed.
