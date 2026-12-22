(* Token coordinates in the original byte stream, before escape decoding.
   Offsets are measured from the remaining scalar suffix, so comments and
   CRLF contribute their full physical width. *)
From Coq Require Import List String Arith Bool Lia ZArith.
Require Import DraftText Literals Scanning Escapes.
Import ListNotations.
Open Scope nat_scope.
Definition width (c:nat) :=
  if (Z.of_nat c <? 128)%Z then 1 else if (Z.of_nat c <? 2048)%Z then 2
  else if (Z.of_nat c <? 65536)%Z then 3 else 4.
Fixpoint octets cs :=
  match cs with [] => 0 | c::r => width c + octets r end.
Lemma byte_width bs z r : encodedScalar bs z r ->
  List.length bs = width (Z.to_nat z) + List.length r.
Proof.
  intros H. inversion H;subst;unfold width,trail in *;cbn [List.length];
    repeat match goal with |- context [if (?a <? ?b)%Z then _ else _] =>
      let E := fresh in destruct (a <? b)%Z eqn:E;[apply Z.ltb_lt in E|apply Z.ltb_ge in E] end;lia.
Qed.
Theorem original_bytes bs cs : utf8 bs cs -> List.length bs = octets cs.
Proof.
  induction 1;auto. cbn [octets]. rewrite (byte_width _ _ _ H),IHutf8. reflexivity.
Qed.
Definition interval := (nat*nat)%type.
Definition atBytes total xs tail := (total - octets xs,total - octets tail).
Inductive scanResult :=
| LocatedTokens (items:list lexeme) (positions:list interval)
| Malformed (position:interval).
Definition erasePositions r :=
  match r with LocatedTokens ts _ => Some ts | Malformed _ => None end.
(* A malformed quoted token starts at the opening quote and ends at the
   first failed decoding step. Return the suffix not consumed by that step. *)
Fixpoint afterHex n xs :=
  match xs with
  | [] => []
  | c::r => match hex c with
    | Some _ => afterHex (S n) r
    | None => if (c =? 125) && (0 <? n) && (n <=? 6) then r else xs end end.
Definition failedEscape xs :=
  match xs with
  | 117::123::r => afterHex 0 r
  | 117::_::r => r
  | _::r => r
  | [] => [] end.
Fixpoint failedQuote fuel q xs : input :=
  match fuel,xs with
  | S n,c::r =>
    if (c =? q) || negb (oneline c) then r else
    if c =? 92 then match escaped false r with
      | Some (_,tail) => failedQuote n q tail
      | None => failedEscape r end
    else failedQuote n q r
  | _,_ => [] end.
Definition failureEnd q rest :=
  if (q =? 34) || (q =? 39) then failedQuote (List.length rest) q rest else rest.
Fixpoint traceTokens total (acc:list interval) fuel angles prev spaced (xs : Escapes.input) : scanResult :=
  match xs,fuel with
  | [],_ => LocatedTokens (rev prev) (rev acc)
  | _,0 => Malformed (total,total)
  | c::rest,S k =>
    let bad := Malformed (atBytes total xs rest) in
    let skip := traceTokens total acc k angles prev true in
    let push := fun p : option (lexeme * Escapes.input) =>
      match p with
      | Some (t,tail) =>
        if adjacent prev spaced t then
          traceTokens total (atBytes total xs tail::acc) k (advanceAngles angles prev t) (t::prev) false tail
        else bad
      | _ => Malformed (atBytes total xs (failureEnd c rest)) end in
    if (c =? 32) || (c =? 9) || (c =? 10) then skip rest else
    if c =? 13 then match rest with d::tail => if d =? 10 then skip tail else bad
                    | [] => bad end else
    if patternPosition prev then
      push (option_map (fun p => (Reg (fst p),snd p)) (regexp xs))
    else match rest with
    | d::more =>
      if (c =? 47) && (d =? 47) then skip (commentLine more)
      else if (c =? 47) && (d =? 42) then
        match commentBlock more with Some tail => skip tail | _ => Malformed (total-octets xs,total) end
      else push (one angles xs)
    | [] => push (one angles xs) end
  end.
Theorem erase_coordinates total acc n a prev space xs :
  erasePositions (traceTokens total acc n a prev space xs) = walk n a prev space xs.
Proof.
  revert acc a prev space xs. induction n;intros acc a prev space [|c rest];try reflexivity.
  cbn [traceTokens walk].
  repeat first [apply IHn | reflexivity |
    match goal with
    | |- context [if ?test then _ else _] => destruct test
    | |- context [match ?term with _ => _ end] => destruct term
    end].
Qed.
Definition coordinates s :=
  match scalars s with
  | None => None
  | Some cs =>
    match traceTokens (String.length s) [] (List.length cs) 0 [] false cs with
    | LocatedTokens ts spans => if forallb legal ts then Some (ts,spans) else None
    | _ => None end end.
Theorem coordinates_exact s : option_map fst (coordinates s) = scanFile s.
Proof.
  unfold coordinates,scanFile. destruct (scalars s) as [cs|];auto.
  rewrite <- (erase_coordinates (String.length s) []).
  destruct (traceTokens _ _ _ _ _ _ _) as [ts spans|];auto.
  cbn [erasePositions]. destruct (forallb legal ts);reflexivity.
Qed.

Fixpoint illegalToken (eof:nat) ts (spans:list interval) :=
  match ts,spans with
  | t::r,p::ps => if legal t then illegalToken eof r ps else p
  | _,_ => (eof,eof) end.
Definition invalidTokenSpan s cs :=
  let n := String.length s in
  match traceTokens n [] (List.length cs) 0 [] false cs with
  | Malformed p => p
  | LocatedTokens ts spans => illegalToken n ts spans end.
