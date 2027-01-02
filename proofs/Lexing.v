(* Byte-to-token frontend for the interval, conditional and family fragments.
   Reject unsupported characters. Comments are separators and never join
   the characters of an operator. Character classes below are ASCII. *)
From Coq Require Import List Bool Arith String Ascii ZArith Lia.
Require Import Kakoi Domains Surface Forms FamilyCheck Literals.
Import ListNotations.
Open Scope char_scope.
Open Scope string_scope.
Open Scope nat_scope.

Definition bytes s := map (fun a => Z.of_nat (nat_of_ascii a)) (list_ascii_of_string s).
Definition digit c := (48 <=? nat_of_ascii c) && (nat_of_ascii c <=? 57).
Definition letter c :=
  let n := nat_of_ascii c in
  ((65 <=? n) && (n <=? 90)) || ((97 <=? n) && (n <=? 122)) || (n =? 95).
Definition identifier c := letter c || digit c.
Fixpoint span (p : ascii -> bool) s :=
  match s with
  | EmptyString => ("","")
  | String c tail => if p c then let '(a,b) := span p tail in (String c a,b)
                    else ("",s) end.
Lemma span_prefix p s : forall a b, span p s = (a,b) -> s = (a ++ b)%string.
Proof.
  induction s; intros x y E; cbn in E.
  - inversion E; reflexivity.
  - destruct (p a); [|inversion E; reflexivity].
    destruct (span p s) eqn:F. inversion E; subst. cbn. f_equal. eauto.
Qed.
Fixpoint number n s :=
  match s with
  | EmptyString => n
  | String c t => number (n*10+(nat_of_ascii c-48)) t end.
Fixpoint skipLine s :=
  match s with EmptyString => "" | String c t =>
    if nat_of_ascii c =? 10 then t else skipLine t end.
Fixpoint skipBlock s :=
  match s with
  | EmptyString => None
  | String "*"%char (String "/"%char more) => Some more
  | String _ rest => skipBlock rest end.
Inductive piece := Word (s : string) | Numeric (n : nat) | Joined (n : nat)
                | Symbol (s : string).
Definition punctuation c :=
  existsb (Ascii.eqb c) (list_ascii_of_string "()[]{};:|.@=<>?-").
Definition two a b :=
  let t := String a (String b "") in
  existsb (String.eqb t) ["..";"=>";"->";"==";"+=";"-="].
Definition blank c :=
  let n := nat_of_ascii c in (n =? 32) || (n =? 9) || (n =? 10).
Fixpoint scan fuel s : option (list piece) :=
  match s,fuel with
  | EmptyString,_ => Some []
  | _,0 => None
  | String c rest,S k =>
    let output := fun t suffix => option_map (cons t) (scan k suffix) in
    if blank c then scan k rest
    else if nat_of_ascii c =? 13 then
      match rest with String d tail => if nat_of_ascii d =? 10 then scan k tail else None
      | _ => None end
    else if letter c then
      let '(name,tail) := span identifier rest in output (Word (String c name)) tail
    else if digit c then
      let '(ds,tail) := span digit rest in
      let n := number (nat_of_ascii c-48) ds in
      match tail with
      | String "?"%char more => output (Joined n) more
      | _ => output (Numeric n) tail end
    else match c,rest with
    | "/"%char,String "/"%char more => scan k (skipLine more)
    | "/"%char,String "*"%char more =>
      match skipBlock more with Some tail => scan k tail | None => None end
    | _,String d more =>
      if two c d then output (Symbol (String c (String d ""))) more
      else if punctuation c then output (Symbol (String c "")) rest else None
    | _,_ => if punctuation c then output (Symbol (String c "")) rest else None
    end end.
Definition lex s :=
  match decode (String.length s) (bytes s) with
  | Some _ => scan (String.length s) s
  | None => None end.
Lemma valid_encoding s ps : lex s = Some ps ->
  exists cs, decoded (bytes s) cs /\ Forall scalar cs.
Proof.
  unfold lex. destruct (decode _ _) as [cs|] eqn:D; [|discriminate].
  intros _. exists cs. apply decode_sound in D. split; [exact D|].
  induction D; [constructor|]. constructor; auto. eapply valid_scalar; eauto.
Qed.

Fixpoint indexOf name ps :=
  match ps with
  | [] => 0
  | Word x::rest => if String.eqb name x then 0 else S (indexOf name rest)
  | _::rest => S (indexOf name rest) end.
Lemma index_exact x ps : In (Word x) ps -> nth_error ps (indexOf x ps) = Some (Word x).
Proof.
  induction ps as [|p ps IH]; [contradiction|]. intros [E|I].
  - subst p. cbn. now rewrite String.eqb_refl.
  - destruct p; cbn; auto. destruct (String.eqb x s) eqn:E; [|auto].
    apply String.eqb_eq in E. now subst.
Qed.
Theorem different_interned_names x y ps :
  In (Word x) ps -> In (Word y) ps ->
  indexOf x ps = indexOf y ps -> x = y.
Proof.
  intros A B E. apply index_exact in A. apply index_exact in B. congruence.
Qed.

Definition reserved : list string :=
  ["type";"family";"is";"fn";"let";"mut";"var";"if";"else";"for";"in";"return";"where";
   "struct";"enum";"array";"true";"false";"odds";"base";"typeof";"int";"i8";
   "i16";"i32";"i64";"u8";"u16";"u32";"u64";"float";"rational";"bool";"char";
   "string";"void"].
Definition contextual := ["test";"pub";"use";"as"].
Definition keywords :=
  [("type",Ty);("family",FamilyKw);("is",IsKw);("fn",FnKw);("let",LetKw);("mut",MutKw);("var",VarKw);
   ("if",IfKw);("else",ElseKw);("for",ForKw);("in",InKw);("return",ReturnKw);
   ("where",WhereKw);("true",TrueKw);("false",FalseKw);("odds",OddsKw);
   ("int",IntKw);("bool",BoolKw)].
Definition actions :=
  [("strict",StrictKw);("clamp",ClampKw);("bounce",BounceKw);
   ("wrap",WrapKw);("respawn",RespawnKw);("evolve",EvolveKw)].
Definition directions := [("underflow",Under);("overflow",Over)].
Definition punctuationTable :=
  [("(",Lp);(")",Rp);("[",Lb);("]",Rb);("{",Lc);("}",Rc);(";",Semi);(":",Colon);
   ("|",Bar);(".",Dot);("..",Dots);("@",At);("=",Assign);("+=",PlusEq);("-=",MinusEq);
   ("==",EqEq);("-",Dash);("<",LtSign);(">",GtSign);("=>",PolicyArrow);("->",ResultArrow);
   ("?",Question)].
Definition tableLookup (table : list (string * token)) x :=
  option_map snd (find (fun e => String.eqb x (fst e)) table).
Definition wordToken pool previous rest name :=
  let ordinary := Some (Id (indexOf name pool)) in
  if existsb (String.eqb name) reserved then tableLookup keywords name else
  match previous with
  | Some FnKw =>
    if String.eqb name "main" then Some Main else
    if String.eqb name "print" then None else ordinary
  | Some Ty | Some FamilyKw => if String.eqb name "print" then None else ordinary
  | Some PolicyArrow => tableLookup actions name
  | Some At => if String.eqb name "writes" then Some WritesKw else None
  | Some Lc | Some Semi => match rest with
     | Symbol s::_ => if String.eqb s "=>" then tableLookup directions name else ordinary
     | _ => ordinary end
  | _ => ordinary end.
Definition classify pool previous rest piece :=
  match piece with
  | Word n => wordToken pool previous rest n
  | Numeric n => Some (Digits n)
  | Joined n => Some (Counted n)
  | Symbol s => tableLookup punctuationTable s end.
Fixpoint tokensOf pool previous pieces : option tokens :=
  match pieces with
  | [] => Some []
  | p::rest =>
    match classify pool previous rest p with
    | Some t => option_map (cons t) (tokensOf pool (Some t) rest)
    | None => None end end.
Definition tokenize s := match lex s with
  | Some ps => tokensOf ps None ps | None => None end.
Definition labels p :=
  match p with
  | Word n => if existsb (String.eqb n) reserved then [[n]] else
    if existsb (String.eqb n) contextual ||
       existsb (fun e => String.eqb n (fst e)) (actions ++ directions ++ [("writes",WritesKw)])%list
    then [[n;"ID"]] else [["ID"]]
  | Numeric _ => [["INT"]]
  | Joined _ => [["INT"];["?"]]
  | Symbol s => [[s]] end.

