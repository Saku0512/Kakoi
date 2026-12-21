(* Derive a register schema and a flow certificate from a source file.
   The declaration fragment supports scalar literals, named interval and
   pattern constraints, immutable and mutable locals, updates and output. *)
From Coq Require Import List Bool String ZArith Arith Lia.
Require Import Kakoi Domains Effects Paths Runtime Actions Calls Language
  Scheduling Integration Refinements Scanning.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Set Implicit Arguments.

Definition test := datum -> bool.
Definition builtin (s : string) : option test :=
  match s with
  | "int" => Some (fun v => match v with Int _ => true | _ => false end)
  | "bool" => Some (fun v => match v with Truth _ => true | _ => false end)
  | "float" => Some (fun v => match v with Float _ => validLiteral v | _ => false end)
  | "char" => Some (fun v => match v with Rune _ => validLiteral v | _ => false end)
  | "string" => Some (fun v => match v with Str _ => validLiteral v | _ => false end)
  | _ => None end.
Definition acceptRange lo hi : test := fun v =>
  match v with Int z => (lo <=? z)%Z && (z <=? hi)%Z | _ => false end.
Definition acceptPattern r : test := fun v =>
  match v with Str cs => validLiteral v && Pattern.matches r cs | _ => false end.
Definition aliases := list (string * test).
Definition findType (ds : aliases) x :=
  match builtin x with
  | Some t => Some t
  | None => option_map snd (find (fun p => String.eqb x (fst p)) ds) end.
Definition fresh (ds : aliases) x :=
  negb (String.eqb x "print" || String.eqb x "main" ||
        existsb (fun p => String.eqb x (fst p)) ds).
Fixpoint header fuel (ds : aliases) (xs : list lexeme) :=
  match fuel with
  | 0 => None
  | S n =>
    match xs with
    | Name "type"::Name x::Mark "="::Name "int"::Mark "["::Constant (Int a)::
      Mark ".."::Constant (Int b)::Mark "]"::Mark ";"::rest =>
        if fresh ds x && (a <=? b)%Z then header n ((x,acceptRange a b)::ds) rest else None
    | Name "type"::Name x::Mark "="::Name "string"::Mark "["::Name "pattern"::
      Mark ":"::Reg r::Mark "]"::Mark ";"::rest =>
        if fresh ds x then header n ((x,acceptPattern r)::ds) rest else None
    | Name "fn"::Name "main"::Mark "("::Mark ")"::Mark "{"::rest => Some (ds,rest)
    | _ => None end end.

Record slot := Slot { spelling : string ; writable : bool ; acceptsValue : test }.
Definition layout := list slot.
Definition position (d : layout) x :=
  option_map fst (find (fun p => String.eqb x (spelling (snd p)))
                         (List.combine (seq 0 (List.length d)) d)).
Definition permitted (d : layout) i :=
  match nth_error d i with Some x => writable x | _ => false end.
Definition validates (d : layout) i v :=
  match nth_error d i with Some x => acceptsValue x v | _ => false end.
Definition schemaOf d := Decls (fun i v => validates d i v = true) (permitted d).
Inductive command :=
| Init (x : slot) (v : datum) | Update (x : string) (v : datum) | Display (xs : list string).
Definition atom t :=
  match t with
  | Constant v => Some v | Name "true" => Some (Truth true)
  | Name "false" => Some (Truth false) | _ => None end.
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
    | Name k::Name x::Mark ":"::Name t::Mark "="::a::Mark ";"::rest =>
      if String.eqb k "let" || String.eqb k "var" then
        match findType ds t,atom a with
        | Some f,Some v => next (Init (Slot x (String.eqb k "var") f) v) rest
        | _,_ => None end else None
    | Name x::Mark "="::a::Mark ";"::rest =>
        match atom a with Some v => next (Update x v) rest | _ => None end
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
Definition storeAt d is x (init : bool) v :=
  match position d x with
  | Some i =>
    if (if init then negb (seen is i) else seen is i && permitted d i)
       && validates d i v then Some i else None
  | _ => None end.
Lemma store_sound d is x init v i : storeAt d is x init v = Some i ->
  declared (schemaOf d) i v /\ canPut (schemaOf d) i (ready d is).
Proof.
  unfold storeAt. destruct (position _ _) as [j|];[|discriminate].
  destruct (_ && _) eqn:E; inversion 1;subst.
  rewrite andb_true_iff in E. split;[exact (proj2 E)|apply write_allowed].
  destruct init;destruct (seen is i);cbn in E |- *;try reflexivity;intuition discriminate.
Qed.
Fixpoint lowerBody d is (code : list command) : option statement :=
  let write := fun x init v (next : nat -> option statement) =>
    match storeAt d is x init v with
    | Some i => option_map (Sequence (Put i (Literal v))) (next i)
    | _ => None end in
  match code with
  | [] => Some (Result (Literal Unit))
  | Init x v::tail => write (spelling x) true v (fun i => lowerBody d (i::is) tail)
  | Update x v::tail => write x false v (fun i => lowerBody d (i::is) tail)
  | Display xs::tail =>
    if match position d "print" with Some i => seen is i | _ => false end then None
    else match readsOf d is xs with
    | Some es => option_map (Sequence (Print es)) (lowerBody d is tail)
    | _ => None end end.
Lemma checked_store M d is x init v i st :
  storeAt d is x init v = Some i ->
  flow M (schemaOf d) void (ready d (i::is)) st None ->
  flow M (schemaOf d) void (ready d is) (Sequence (Put i (Literal v)) st) None.
Proof.
  intros E T. destruct (store_sound d is x init v E) as [V P].
  eapply Chain; [|exact T]. eapply Join; [|apply ready_after].
  apply Assign; [apply Value;exact V|exact P|cbn;tauto].
Qed.
Theorem body_checked M d code is st : lowerBody d is code = Some st ->
  flow M (schemaOf d) void (ready d is) st None.
Proof.
  revert is st. induction code as [|c tail IH]; intros is st H.
  - inversion H;subst. eapply Exit,Value. reflexivity.
  - destruct c as [x v|x v|xs]; cbn [lowerBody] in H.
    + destruct (storeAt d is (spelling x) true v) as [i|] eqn:E;[|discriminate].
      destruct (lowerBody _ _ _) eqn:F;inversion H;subst.
      eapply checked_store;[exact E|apply IH;exact F].
    + destruct (storeAt d is x false v) as [i|] eqn:E;[|discriminate].
      destruct (lowerBody _ _ _) eqn:F;inversion H;subst.
      eapply checked_store;[exact E|apply IH;exact F].
    + destruct (match position d "print" with Some i => seen is i | _ => false end);
        [discriminate|].
      destruct (readsOf d is xs) eqn:E;[|discriminate].
      destruct (lowerBody _ _ _) eqn:F;inversion H;subst.
      destruct (reads_typed M d is xs E) as [ts T].
      eapply Chain; [eapply Output;exact T|apply IH;exact F].
Qed.
Definition entryPoint d st := Function 0 [] void (schemaOf d) (Sequence Skip st).
Definition construct code :=
  let d := slots code in option_map (entryPoint d) (lowerBody d [] code).
Theorem constructed code f : construct code = Some f ->
  wellFormed [f] /\ address [f] 0 = 0 /\ inputs f = [] /\ output f = void.
Proof.
  unfold construct. cbv zeta. destruct (lowerBody _ _ _) eqn:E;inversion 1;subst.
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

Definition mixed :=
"type Code = string[pattern: /^[A-Z]{3}-[0-9]{4}$/];
 type Hour = int[0..23];
 fn main() {
   let code: Code = ""ABC-0512"";
   var hour: Hour = 9;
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
  "type Code=string[pattern:/[A-Z]+/];fn main(){let c:Code=""Ab"";}" = None.
Proof. vm_compute. reflexivity. Qed.
Example immutable : loadSource 120 "fn main(){let a:int=0;a=1;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example before_initialization : loadSource 120 "fn main(){print(a);var a:int=0;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example duplicate_name : loadSource 120 "fn main(){var x:int=0;let x:int=3;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example outside : loadSource 120 "type T=int[0..2];fn main(){var x:T=0;x=3;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example wrong_base : loadSource 120 "fn main(){var n:int=1;n=1.0;}" = None.
Proof. vm_compute. reflexivity. Qed.
Example hidden_print : loadSource 120 "fn main(){let print:int=2;print(print);}" = None.
Proof. vm_compute. reflexivity. Qed.
