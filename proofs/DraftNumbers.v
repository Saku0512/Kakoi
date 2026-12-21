(* Mathematical binary64 rules. SpecFloat supplies only a carrier and
   constructors. No parser, arithmetic library or checker is invoked. *)
From Coq Require Import ZArith Bool Floats.SpecFloat.
Open Scope Z_scope.
Definition magnitude x :=
  match x with S754_finite _ m e => 2^(e+1074) * Z.pos m | _ => 0 end.
Definition signBit x :=
  match x with S754_zero b | S754_infinity b | S754_finite b _ _ => b
             | S754_nan => false end.
Definition scaled x := if signBit x then -magnitude x else magnitude x.
Definition canonical x :=
  match x with
  | S754_finite _ m e => -1074 <= e <= 971 /\ Z.pos m < 2^53 /\
    (e = -1074 \/ 2^52 <= Z.pos m)
  | _ => True end.
(* One unit represents 2^-1074. The spacing doubles at each power of
   two above the smallest normal binade. Ties select an even coefficient. *)
Definition spacing n d s := 0 <= s /\ n < d * 2^s * 2^53 /\
  (s = 0 \/ d * 2^s * 2^52 <= n).
Definition closest n step m :=
  2 * Z.abs (n - step*m) <= step /\
  (2 * Z.abs (n - step*m) = step -> Z.Even m).
Definition encoded b k f :=
  canonical f /\ signBit f = b /\
  ((k >= 2^2098 /\ f = S754_infinity b) \/
   (k < 2^2098 /\ magnitude f = k /\
    match f with S754_zero _ | S754_finite _ _ _ => True | _ => False end)).
Definition rounds b n d f :=
  exists s m, spacing n d s /\ closest n (d * 2^s) m /\ encoded b (2^s*m) f.
Definition flipped x :=
  match x with
  | S754_nan => S754_nan
  | S754_zero b => S754_zero (negb b)
  | S754_finite b m e => S754_finite (negb b) m e
  | S754_infinity b => S754_infinity (negb b) end.
Definition plusRule x y f :=
  match x,y with
  | S754_nan,_ | _,S754_nan => f = S754_nan
  | S754_infinity a,S754_infinity b =>
    (a = b /\ f = S754_infinity a) \/ (a <> b /\ f = S754_nan)
  | S754_infinity a,_ | _,S754_infinity a => f = S754_infinity a
  | _,_ => let n := scaled x + scaled y in
    rounds (if n =? 0 then signBit x && signBit y else n <? 0) (Z.abs n) 1 f end.
Definition productRule x y f :=
  let b := xorb (signBit x) (signBit y) in
  match x,y with
  | S754_nan,_ | _,S754_nan | S754_infinity _,S754_zero _ | S754_zero _,S754_infinity _ =>
      f = S754_nan
  | S754_infinity _,_ | _,S754_infinity _ => f = S754_infinity b
  | _,_ => rounds b (magnitude x * magnitude y) (2^1074) f end.
Definition quotientRule x y f :=
  let b := xorb (signBit x) (signBit y) in
  match x,y with
  | S754_nan,_ | _,S754_nan | S754_zero _,S754_zero _ | S754_infinity _,S754_infinity _ =>
      f = S754_nan
  | _,S754_zero _ | S754_infinity _,_ => f = S754_infinity b
  | _,S754_infinity _ => f = S754_zero b
  | _,_ => rounds b (magnitude x * 2^1074) (magnitude y) f end.
Definition numericOrder x y :=
  match x,y with
  | S754_nan,_ | _,S754_nan => None
  | S754_infinity a,S754_infinity b =>
      Some (Z.compare (if a then -1 else 1) (if b then -1 else 1))
  | S754_infinity a,_ => Some (if a then Lt else Gt)
  | _,S754_infinity b => Some (if b then Gt else Lt)
  | _,_ => Some (Z.compare (scaled x) (scaled y)) end.
