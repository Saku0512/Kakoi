(* Quoted literals and pattern tokens share a scalar escape decoder.
   Values in the input list are Unicode scalar numbers, not bytes. *)
From Coq Require Import List Bool Arith Lia String ZArith.
Require Import Kakoi Domains Frontend Literals Lexing Patterns.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.

Definition input := list nat.
Definition reader (T : Type) := input -> option (T * input).
Definition digits c := (48 <=? c) && (c <=? 57).
Definition hex c :=
  if digits c then Some (c-48) else
  if (65 <=? c) && (c <=? 70) then Some (c-55) else
  if (97 <=? c) && (c <=? 102) then Some (c-87) else None.
Fixpoint unicode n acc (xs : input) : option (nat * input) :=
  match xs with
  | [] => None
  | c::rest =>
    if c =? 125 then
       if (0 <? n) && scalarb acc then Some (acc,rest) else None
    else if n <? 6 then match hex c with
      | None => None
      | Some v => unicode (S n) (16*acc+v) rest end
    else None end.
Definition escaped (pattern : bool) : reader nat := fun xs =>
  match xs with
  | [] => None
  | c::rest =>
    if c =? 117 then match rest with h::tail => if h =? 123 then unicode 0 0 tail else None | _ => None end
    else if c =? 110 then Some (10,rest)
    else if c =? 114 then Some (13,rest)
    else if c =? 116 then Some (9,rest)
    else if existsb (Nat.eqb c)
      (if pattern then [46;94;36;124;63;42;43;40;41;91;93;123;125;47;45;92]
       else [34;39;92]) then Some (c,rest) else None end.
Definition oneline c := negb ((c =? 10) || (c =? 13)).
Fixpoint quoted fuel stop (xs : input) : option (input * input) :=
  match fuel,xs with
  | S k,c::rest =>
    if c =? stop then Some ([],rest)
    else match (if c =? 92 then escaped false rest else
                  if oneline c then Some (c,rest) else None) with
    | Some (x,tail) => option_map (fun p => (x::fst p,snd p)) (quoted k stop tail)
    | None => None end
  | _,_ => None end.
Definition quotedValue (q : nat) : reader datum := fun xs =>
  match quoted (List.length xs) q xs with
  | Some (cs,tail) =>
    if forallb scalarb cs then
      if q =? 34 then Some (Str cs,tail)
      else match cs with [x] => Some (Rune x,tail) | _ => None end
    else None
  | _ => None end.
Theorem quoted_sort q xs v rest : quotedValue q xs = Some (v,rest) ->
  (if q =? 34 then strings else runes) v.
Proof.
  unfold quotedValue. destruct (quoted _ _ _) as [[cs tail]|]; [|discriminate].
  destruct (forallb _ _) eqn:E; [|discriminate]. apply scalar_checked in E.
  destruct (q =? 34).
  - inversion 1;subst. eexists;auto.
  - destruct cs as [|x [|y more]];try discriminate. inversion 1;subst.
    inversion E;subst. exists x;auto.
Qed.
Definition inClass : reader nat := fun xs =>
  match xs with
  | [] => None
  | c::rest =>
    if c =? 92 then escaped true rest else
    if oneline c && negb (existsb (Nat.eqb c) [47;93;45]) then Some (c,rest) else None end.
Fixpoint ranges fuel (xs : input) : option (list Patterns.span * input) :=
  match fuel,xs with
  | S k,c::rest =>
    if c =? 93 then Some ([],rest) else
    match inClass xs with
    | Some (a,tail) =>
      match (match tail with h::more => if h =? 45 then inClass more else Some (a,tail) | _ => Some (a,tail) end) with
      | Some (b,more) =>
        option_map (fun p => ((a,b)::fst p,snd p)) (ranges k more)
      | _ => None end
    | _ => None end
  | _,_ => None end.
Definition bracket : reader Patterns.token := fun xs =>
  let '(neg,tail) := match xs with h::rest => if h =? 94 then (true,rest) else (false,xs) | _ => (false,xs) end in
  option_map (fun p => (Bracket neg (fst p),snd p)) (ranges (List.length tail) tail).
Fixpoint decimalCount n (xs : input) :=
  match xs with
  | [] => (n,[])
  | c::rest => if digits c then decimalCount (10*n+(c-48)) rest else (n,xs) end.
Definition count : reader nat := fun xs =>
  match xs with c::_ => if digits c then Some (decimalCount 0 xs) else None
  | _ => None end.
Definition braces : reader quantifier := fun xs =>
  match count xs with
  | Some (n,h::tail) =>
    if h =? 125 then Some (Exactly n,tail) else
    if h =? 44 then match tail with
    | c::more =>
      if c =? 125 then Some (Lower n,more) else
      match count tail with
      | Some (m,b::rest) => if b =? 125 then Some (Between n m,rest) else None
      | _ => None end
    | _ => None end else None
  | _ => None end.
Definition punct : list (nat * Patterns.token) :=
  [(94,BeginAnchor);(36,EndAnchor);(40,OpenGroup);(41,CloseGroup);(124,Separator);
   (46,AnyScalar);(63,Quantify Optional);(42,Quantify ZeroPlus);(43,Quantify OnePlus)].
Definition nextToken c (rest : input) :=
  if c =? 92 then option_map (fun p => (Glyph (fst p),snd p)) (escaped true rest)
  else if c =? 91 then bracket rest
  else if c =? 123 then option_map (fun p => (Quantify (fst p),snd p)) (braces rest)
  else if oneline c && negb ((c =? 93) || (c =? 125)) then
    match find (fun p => c =? fst p) punct with
    | Some (_,t) => Some (t,rest) | _ => Some (Glyph c,rest) end
  else None.
Fixpoint patternTokens fuel (xs : input) : option (list Patterns.token * input) :=
  match fuel,xs with
  | S k,c::rest =>
    if c =? 47 then Some ([],rest) else
    match nextToken c rest with
    | Some (t,tail) => option_map (fun p => (t::fst p,snd p)) (patternTokens k tail)
    | _ => None end
  | _,_ => None end.
Definition regexp : reader Pattern.regex := fun xs =>
  match xs with
  | c::rest => if c =? 47 then
    match patternTokens (List.length rest) rest with
    | Some (ts,tail) => option_map (fun r => (r,tail)) (Patterns.parse ts)
    | _ => None end else None
  | _ => None end.
Definition scalars s := decode (String.length s) (bytes s).
Definition matchesSource pattern text :=
  match scalars pattern,scalars text with
  | Some xs,Some cs => match regexp xs with
    | Some (r,[]) => Some (Pattern.matches r cs) | _ => None end
  | _,_ => None end.
Lemma decoded_scalars s cs : scalars s = Some cs -> Forall scalar cs.
Proof.
  unfold scalars. intros H. apply decode_sound in H. induction H.
  - constructor.
  - constructor;auto. eapply valid_scalar;eauto.
Qed.
Theorem source_match pattern text : matchesSource pattern text = Some true <->
  exists xs cs r, scalars pattern = Some xs /\ scalars text = Some cs /\
    Forall scalar xs /\ Forall scalar cs /\ regexp xs = Some (r,[]) /\ Pattern.lang r cs.
Proof.
  unfold matchesSource. split.
  - destruct (scalars pattern) as [xs|] eqn:P;[|discriminate].
    destruct (scalars text) as [cs|] eqn:T;[|discriminate].
    destruct (regexp xs) as [[r [|c tail]]|] eqn:R;try discriminate.
    intros E. exists xs,cs,r. repeat split; eauto using decoded_scalars.
    apply Pattern.full_match. congruence.
  - intros [xs [cs [r [P [T [_ [_ [R H]]]]]]]].
    rewrite P,T,R. apply Pattern.full_match in H. now rewrite H.
Qed.
Example productCode : matchesSource "/^[A-Z]{3}-[0-9]{4}$/" "ABC-0512" = Some true.
Proof. vm_compute. reflexivity. Qed.
Example delimiter : matchesSource "/[\/\-]+/" "/-" = Some true.
Proof. vm_compute. reflexivity. Qed.
Example rejectEscape : matchesSource "/\d/" "0" = None.
Proof. vm_compute. reflexivity. Qed.
Example rejectOrder : matchesSource "/a{3,2}/" "aa" = None.
Proof. vm_compute. reflexivity. Qed.
Example surrogate : matchesSource "/\u{D800}/" "" = None.
Proof. vm_compute. reflexivity. Qed.
Example rejectWidth : matchesSource "/\u{0000041}/" "A" = None.
Proof. vm_compute. reflexivity. Qed.
Example escapedScalar : matchesSource "/\u{41}{1,}/" "AAA" = Some true.
Proof. vm_compute. reflexivity. Qed.
