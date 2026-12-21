(* Formatting is a relation. Input leaves are already prepared. A
   record may arrive in any order and the output must be a sorted
   permutation of the rendered entries. *)
From Coq Require Import List String Ascii ZArith Sorting.Sorted Sorting.Permutation.
Require Import DraftText.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Definition octets s := map (fun a => Z.of_nat (nat_of_ascii a)) (list_ascii_of_string s).
Definition orderFields (a b:string*string) := String.compare (fst a) (fst b) <> Gt.
Definition entry (p:string*string) := (fst p ++ ": " ++ snd p)%string.
Definition comma (xs:list string) := String.concat ", " xs.
Inductive doc :=
| Prepared (s:string)
| Characters (cs:list nat)
| Elements (ds:list doc)
| Named (ds:list (string * doc)).
Inductive printed : doc -> string -> Prop :=
| Copy s : printed (Prepared s) s
| Unicode cs s : utf8 (octets s) cs -> printed (Characters cs) s
| ArrayText ds ss : Forall2 printed ds ss ->
    printed (Elements ds) ("[" ++ comma ss ++ "]")%string
| RecordText ds ss sorted :
    Forall2 (fun p q => fst p = fst q /\ printed (snd p) (snd q)) ds ss ->
    Permutation ss sorted -> Sorted orderFields sorted ->
    printed (Named ds) ("{" ++ comma (map entry sorted) ++ "}")%string.
Definition wholeLine ds bs := exists ss, Forall2 printed ds ss /\
  bs = map nat_of_ascii (list_ascii_of_string (String.concat " " ss)) ++ [10%nat].
