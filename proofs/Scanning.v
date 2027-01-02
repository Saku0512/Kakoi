(* A scanner for the terminal alphabet of the full EBNF. Keep the decoded
   payloads for later checking. The EBNF consumes only terminal labels. *)
From Coq Require Import List Bool ZArith String Ascii.
Require Import Kakoi Domains Frontend Literals Recognition Grammar Lexing Patterns Escapes.
Import ListNotations.
Open Scope string_scope.
Open Scope nat_scope.
Inductive lexeme :=
| Name (s : string) | Mark (s : string)
| Constant (v : datum) | Reg (r : Pattern.regex).
Definition contextual :=
  ["test";"pub";"use";"as";"min";"max";"size";"weight";"step";"len";"bytes";"chars";"pattern";"prefix";
   "suffix";"contains";"lex";"unique";"sorted";"asc";"desc";"underflow";"overflow";
   "evolve";"strict";"clamp";"wrap";"bounce";"random";"respawn";"die";"immortal";
   "expires";"uses";"writes";"s"].
Definition terminals t :=
  match t with
  | Name w => if existsb (String.eqb w) reserved then [w] else
              if existsb (String.eqb w) contextual then [w;"ID"] else ["ID"]
  | Mark w => [w]
  | Constant (Int _) => ["INT"] | Constant (Float _) => ["FLOAT"]
  | Constant (Rune _) => ["CHAR"] | Constant (Str _) => ["STRING"]
  | Constant _ => [] | Reg _ => ["REGEX"] end.
Definition asciiChar c := String (ascii_of_nat c) "".
Definition wordStart c :=
  ((65 <=? c) && (c <=? 90)) || ((97 <=? c) && (c <=? 122)) || (c =? 95).
Fixpoint word (xs : Escapes.input) : string * Escapes.input :=
  match xs with
  | [] => ("",[])
  | c::rest => if wordStart c || digits c then
    let '(s,tail) := word rest in (String (ascii_of_nat c) s,tail)
    else ("",xs) end.
Fixpoint accumulate (z : Z) places (xs : Escapes.input) :=
  match xs with
  | [] => (z,places,[])
  | c::rest => if digits c then
    accumulate (10*z + Z.of_nat (c-48))%Z (S places) rest else (z,places,xs) end.
Definition numeral : reader datum := fun xs =>
  let '(z,_,rest) := accumulate 0 0 xs in
  match rest with
  | dot::d::tail =>
    if (dot =? 46) && digits d then
      let '(v,n,more) := accumulate z 0 (d::tail) in
      option_map (fun f => (Float f,more)) (decimal false v (Z.of_nat n))
    else Some (Int z,rest)
  | _ => Some (Int z,rest) end.
Definition pairMarks := ["..";"::";"=>";"->";"==";"!=";"<=";">=";"+=";"-=";"||";"&&"].
Definition oneMarks :=
  ["(";")";"[";"]";"{";"}";";";":";",";"|";"&";".";"@";"=";"!";"+";"-";"*";
   "/";"%";"<";">";"?"].
Definition symbol angles : reader string := fun xs =>
  match xs with
  | [] => None
  | h::rest =>
    let single := if h =? 92 then Some ("DIFF",rest) else
      if (h <? 128) && existsb (String.eqb (asciiChar h)) oneMarks
      then Some (asciiChar h,rest) else None in
    match rest with
    | [] => single
    | d::tail =>
      let pair := asciiChar h ++ asciiChar d in
      if (h <? 128) && (d <? 128) && negb ((0 <? angles) && (h =? 62)) &&
         existsb (String.eqb pair) pairMarks then Some (pair,tail) else single
    end end.
Definition one angles : reader lexeme := fun xs =>
  match xs with
  | [] => None
  | c::rest =>
    if wordStart c then let '(w,t) := word xs in Some (Name w,t)
    else if digits c then option_map (fun p => (Constant (fst p),snd p)) (numeral xs)
    else if (c =? 34) || (c =? 39) then
      option_map (fun p => (Constant (fst p),snd p)) (quotedValue c rest)
    else option_map (fun p => (Mark (fst p),snd p)) (symbol angles xs)
  end.
Fixpoint commentLine (xs : Escapes.input) :=
  match xs with [] => [] | c::rest => if c =? 10 then rest else commentLine rest end.
Fixpoint commentBlock (xs : Escapes.input) : option Escapes.input :=
  match xs with c::((d::more) as tail) =>
    if (c =? 42) && (d =? 47) then Some more else commentBlock tail
  | _ => None end.
Fixpoint inConstraint depth prev :=
  match prev with
  | [] => false
  | Mark "]"::tail | Mark ")"::tail | Mark "}"::tail => inConstraint (S depth) tail
  | Mark opener::tail =>
    if existsb (String.eqb opener) ["[";"(";"{"] then
      match depth with 0 => String.eqb opener "[" | S n => inConstraint n tail end
    else inConstraint depth tail
  | _::tail => inConstraint depth tail end.
Definition patternPosition prev :=
  match prev with
  | Mark ":" :: Name "pattern" :: Mark sep :: _ =>
      String.eqb sep "[" || (String.eqb sep "," && inConstraint 0 prev)
  | _ => false end.
Definition followsNumber prev := match prev with Constant (Int _)::_ => true | _ => false end.
Definition adjacent prev spaced t :=
  negb (spaced && followsNumber prev &&
    match t with Mark "?" | Name "s" | Name "min" => true | _ => false end).
Definition advanceAngles angles prev t :=
  match prev,t with
  | Name "array"::_, Mark "<" => S angles
  | _,Mark ">" => Nat.pred angles
  | _,_ => angles end.
Fixpoint walk fuel angles prev spaced (xs : Escapes.input) : option (list lexeme) :=
  match xs,fuel with
  | [],_ => Some (rev prev)
  | _,0 => None
  | c::rest,S k =>
    let skip := walk k angles prev true in
    let push := fun p : option (lexeme * Escapes.input) =>
      match p with
      | Some (t,tail) =>
        if adjacent prev spaced t then
          walk k (advanceAngles angles prev t) (t::prev) false tail
        else None
      | _ => None end in
    if (c =? 32) || (c =? 9) || (c =? 10) then skip rest else
    if c =? 13 then match rest with d::tail => if d =? 10 then skip tail else None
                    | [] => None end else
    if patternPosition prev then
      push (option_map (fun p => (Reg (fst p),snd p)) (regexp xs))
    else match rest with
    | d::more =>
      if (c =? 47) && (d =? 47) then skip (commentLine more)
      else if (c =? 47) && (d =? 42) then
        match commentBlock more with Some tail => skip tail | _ => None end
      else push (one angles xs)
    | [] => push (one angles xs) end
  end.
Definition literalDomain v : sort :=
  match v with Int _ => ints | Float _ => floats | Rune _ => runes | Str _ => strings
  | Truth _ => bools | _ => fun _ => False end.
Definition validLiteral v :=
  match v with
  | Int _ | Truth _ => true
  | Float f => match f with SpecFloat.S754_infinity _ | SpecFloat.S754_nan => false
                          | _ => SpecFloat.valid_binary 53 1024 f end
  | Rune c => scalarb c | Str cs => forallb scalarb cs
  | _ => false end.
Lemma literal_sound v : validLiteral v = true -> literalDomain v v.
Proof.
  destruct v; cbn [validLiteral literalDomain]; try discriminate; intros E.
  - eexists;reflexivity.
  - eexists;reflexivity.
  - destruct x; try discriminate; eexists;split;try reflexivity;exact E.
  - eexists;split;[reflexivity|]. assert (H : Forall scalar [c]).
    { apply scalar_checked. cbn [forallb]. now rewrite E. } inversion H;assumption.
  - eexists;split;[reflexivity|]. now apply scalar_checked.
Qed.
Definition legal t := match t with Constant v => validLiteral v | _ => true end.
Definition scanFile source :=
  match scalars source with
  | Some cs => match walk (List.length cs) 0 [] false cs with
    | Some ts => if forallb legal ts then Some ts else None
    | _ => None end
  | _ => None end.
Definition recognizeFile depth source :=
  match scanFile source with
  | Some ts => if accepts draft depth (Link "program") (map terminals ts) then Some ts else None
  | _ => None end.
Definition recognized source ts :=
  (exists cs, decoded (bytes source) cs /\ Forall scalar cs /\
        walk (List.length cs) 0 [] false cs = Some ts) /\
  derives draft (Link "program") (map terminals ts) [] /\
  (forall v, In (Constant v) ts -> literalDomain v v).
Theorem recognized_file depth source ts :
  recognizeFile depth source = Some ts -> recognized source ts.
Proof.
  unfold recognizeFile,scanFile. destruct (scalars source) eqn:S;[|discriminate].
  destruct (walk _ _ _ _ _) eqn:W;[|discriminate].
  destruct (forallb legal _) eqn:V;[|discriminate].
  destruct (accepts _ _ _ _) eqn:A; inversion 1;subst.
  split.
  - exists l. split;[eapply decode_sound;exact S|]. split;[eapply decoded_scalars;eauto|exact W].
  - split;[apply full_input;eauto|]. intros v K. apply literal_sound.
    eapply (proj1 (forallb_forall legal _) V _ K).
Qed.
Theorem depth_sufficient source ts :
  scanFile source = Some ts -> derives draft (Link "program") (map terminals ts) [] ->
  exists depth, recognizeFile depth source = Some ts.
Proof.
  intros S G. apply full_input in G as [depth G]. exists depth.
  unfold recognizeFile. now rewrite S,G.
Qed.
Definition syntaxOK source :=
  match recognizeFile 120 source with Some _ => true | _ => false end.
Example close_policy : syntaxOK "type A is array<int>=> strict;" = true.
Proof. vm_compute. reflexivity. Qed.
Example close_assign :
  syntaxOK "fn main(){let a:array<array<int>>=[[1]];print(a[0][0]>=1);}" = true.
Proof. vm_compute. reflexivity. Qed.
Example code_pattern : syntaxOK "type Code is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];" = true.
Proof. vm_compute. reflexivity. Qed.
Example reject_pattern_comment : syntaxOK "type C is string[pattern: /* comment */ /a/];" = false.
Proof. vm_compute. reflexivity. Qed.
Example pattern_field :
  syntaxOK "fn main(){print({a:1,pattern: /* note */ 2});}" = true.
Proof. vm_compute. reflexivity. Qed.
Example limits : syntaxOK "type Digit is int[0..9] @expires(3min) @uses(1);" = true.
Proof. vm_compute. reflexivity. Qed.
Example separated_unit : syntaxOK "type T is int @expires(3 min);" = false.
Proof. vm_compute. reflexivity. Qed.
Example separated_draw : syntaxOK "fn main(){let a:int=3/* gap */?T;}" = false.
Proof. vm_compute. reflexivity. Qed.
Example floating_ranges : syntaxOK "type T is float[0.1..2.0];" = true.
Proof. vm_compute. reflexivity. Qed.
Example quoted_text :
  syntaxOK "fn main(){print('ハ',""e\u{301}"",'\n');}" = true.
Proof. vm_compute. reflexivity. Qed.
Example bad_char : syntaxOK "fn main(){print('ab');}" = false.
Proof. vm_compute. reflexivity. Qed.
Example attack_syntax : syntaxOK
"type HP is int[0..100] => clamp;
 type Damage is int[5..20];
 type Critical is Damage[18..20];
 type Miss is Damage[5];
 type Normal is Damage \ (Critical | Miss);
 fn attack(hp: HP) -> HP {
   let damage: Damage = ?Damage;
   if (damage in Critical) {return hp - base(damage) * 2;}
   else if (damage in Normal) {return hp - base(damage);}
   else {return hp;}
 }
 fn main() {
   let mut hp:HP=100;
   for (turn in int[1..5]) {hp = attack(hp); print(turn,hp);}
 }" = true.
Proof. vm_compute. reflexivity. Qed.
