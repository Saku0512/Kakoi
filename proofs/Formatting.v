(* Source-level printers are closed over descriptors before erasure. The
   machine still records raw values for tests and permission accounting. *)
From Coq Require Import List Bool Arith String Ascii ZArith Lia Numbers.DecimalString
  Numbers.DecimalZ QArith.QArith QArith.Qcanon Floats.SpecFloat.
Require Import Kakoi Domains Runtime Paths Actions Binary64 Literals Schema.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope Z_scope.
Definition decimalText z := NilEmpty.string_of_int (Z.to_int z).
Lemma decimal_roundtrip z :
  option_map Z.of_int (NilEmpty.int_of_string (decimalText z)) = Some z.
Proof. unfold decimalText. rewrite NilEmpty.isi. cbn [option_map]. now rewrite DecimalZ.of_to. Qed.
Definition fractionText (q:Qc) :=
  let n := Qnum q in let d := Z.pos (Qden q) in
  if n =? 0 then "0" else if d =? 1 then decimalText n
  else (decimalText n ++ "/" ++ decimalText d)%string.
Definition zeros k := string_of_list_ascii (repeat "0"%char k).
Definition displayGrid m e :=
  let s := decimalText m in let n := String.length s in
  if 0 <=? e then (s ++ zeros (Z.to_nat e) ++ ".0")%string else
  let k := Z.to_nat (-e) in
  if Nat.leb n k then ("0." ++ zeros (k-n) ++ s)%string
  else (substring 0 (n-k) s ++ "." ++ substring (n-k) k s)%string.

(* Work in units of 2^-1074. Try successively finer decimal grids.
   At a power of two the rounding interval can be asymmetric. Check
   the neighbour across the exact value too, in nearest-even order. *)
Definition unitScale := 2^1074.
Definition roundTrips x m e :=
  (0 <? m) && (units (round64 false (m * 10^(Z.max e 0) * unitScale)
                                   (10^(Z.max (-e) 0))) =? x).
Definition candidate x e :=
  let n := x * 10^(Z.max (-e) 0) in
  let d := unitScale * 10^(Z.max e 0) in
  let a := nearest n d in
  let b := if a =? n/d then a+1 else a-1 in
  if roundTrips x a e then Some a else if roundTrips x b e then Some b else None.
Fixpoint chooseDecimal (fuel:nat) x e : option (Z * Z) :=
  match fuel with
  | O => None
  | S k => match candidate x e with
    | Some m => Some (m,e)
    | None => chooseDecimal k x (e-1) end end.
Lemma candidate_back x e m : candidate x e = Some m -> roundTrips x m e = true.
Proof.
  unfold candidate. cbv zeta. destruct (roundTrips _ _ _) eqn:E;[now inversion 1;subst|].
  match goal with |- (if ?test then _ else _) = _ -> _ => destruct test eqn:F end; [inversion 1;subst;exact F|discriminate].
Qed.
Theorem grid_selection n x start m e :
  chooseDecimal n x start = Some (m,e) ->
  roundTrips x m e = true /\ e <= start /\
  forall i, e < i <= start -> candidate x i = None.
Proof.
  revert start. induction n;intro start;cbn [chooseDecimal];[discriminate|].
  destruct (candidate x start) eqn:E.
  - inversion 1;subst. split;[apply candidate_back;assumption|]. split;[lia|intros;lia].
  - intro H. destruct (IHn _ H) as [R [B A]]. split;[assumption|]. split;[lia|].
    intros i J. destruct (Z.eq_dec i start);[now subst|apply A;lia].
Qed.
Definition magnitudeText x :=
  let e := Z.of_nat (String.length (decimalText x)) -
           Z.of_nat (String.length (decimalText unitScale)) in
  match chooseDecimal 18 x e with
  | Some (m,k) => displayGrid m k
  | None => displayGrid (x*5^1074) (-1074) end.
Definition signText (b:bool) := if b then "-" else "".
Definition floatText f :=
  match f with
  | S754_nan => "NaN"
  | S754_zero b => (signText b ++ "0.0")%string
  | S754_infinity b => (signText b ++ "Infinity")%string
  | S754_finite b _ _ => (signText b ++ magnitudeText (units f))%string end.

Definition charByte z := ascii_of_nat (Z.to_nat z).
Definition continuation z := charByte (128 + z mod 64).
Definition encodeRune (v:nat) :=
  let z := Z.of_nat v in
  if z <? 128 then [charByte z] else
  if z <? 2048 then [charByte (192+z/64);continuation z] else
  if z <? 65536 then [charByte (224+z/4096);continuation (z/64);continuation z] else
  [charByte (240+z/262144);continuation (z/4096);continuation (z/64);continuation z].
Definition join := String.concat ", ".
Definition fieldText := (string*string)%type.
Fixpoint addField (a:fieldText) (xs:list fieldText) :=
  match xs with [] => [a] | x::rest =>
    match String.compare (fst a) (fst x) with Lt => a::xs | _ => x::addField a rest end end.
Definition renderFields (xs:list fieldText) :=
  ("{" ++ join (map (fun p => fst p ++ ": " ++ snd p)%string
                    (fold_right addField [] xs)) ++ "}")%string.
Fixpoint displayValue (d:desc) : datum -> string :=
  match d with D _ _ opts children =>
    let ps := map (fun p => (fst p,displayValue (snd p))) children in
    fun v => match v with
    | Unit => ""
    | Truth b => if b then "true" else "false"
    | Int z | FamilyData _ z => decimalText z
    | Ratio q => fractionText q
    | Float f => floatText f
    | Rune c => string_of_list_ascii (encodeRune c)
    | Str cs => string_of_list_ascii (flat_map encodeRune cs)
    | Enum _ j => fst (nth j (variants opts) ("",1%nat))
    | Array vs => match ps with
      | [(_,render)] => ("[" ++ join (map render vs) ++ "]")%string
      | _ => "" end
    | RecordData items => renderFields (map (fun pair =>
        let '(i,w) := pair in let '(n,show) := nth i ps ("",fun _ => "") in (n,show w)) items)
    end end.
Definition joinedText ds vs :=
  String.concat " " (map (fun p => displayValue (fst p) (snd p)) (List.combine ds vs)).
Definition renderLine ds vs :=
  asciiCodes (joinedText ds vs) ++ [10%nat].
Theorem emission w ds vs :
  let t := outputLine w vs (renderLine ds) in
  bytesOut t = bytesOut w ++ (asciiCodes (joinedText ds vs) ++ [10%nat]) /\
  balances t = balances w /\ entropy t = entropy w /\ instant t = instant w /\
  transcript t = transcript w ++ [vs].
Proof. repeat split;reflexivity. Qed.
Theorem suppressed w n vs m render :
  (n <= List.length vs)%nat -> forallb (alive w) (firstn n vs) = false ->
  stepOp (Line render n) (Frame m vs w) = fail DeadlineReached.
Proof. intros N X. cbn [stepOp]. rewrite (proj2 (Nat.leb_le _ _) N),X. reflexivity. Qed.
