(* Exercise grammar productions through entire source files. Core entries are
   typechecked below. Project-only syntax is parsed here because the project
   loader resolves and removes it before invoking the core checker. Only
   traces of complete parses count. Backtracked prefixes do not. *)
From Coq Require Import List String Bool.
Require Import Recognition Grammar Scanning Modules Attack ExtendedTests.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Definition route := (input * list string)%type.
Definition extend (next:input -> list route) (l:route) :=
  map (fun r => (fst r,snd l ++ snd r)) (next (fst l)).
Fixpoint traces fuel pat xs : list route :=
  match fuel with
  | 0 => []
  | S k =>
    match pat with
    | Empty => [(xs,[])]
    | Terminal t =>
      match xs with [] => [] | labels::rest =>
        if in_dec string_dec t labels then [(rest,[])] else [] end
    | Link n => map (fun p => (fst p,n::snd p)) (traces k (draft n) xs)
    | Either l r => traces k l xs ++ traces k r xs
    | Then l r => flat_map (extend (traces k r)) (traces k l xs)
    | Many p => (xs,[])::flat_map (extend (traces k (Many p))) (traces k p xs)
    end end.
Theorem trace_sound fuel p xs ys ns :
  In (ys,ns) (traces fuel p xs) -> derives draft p xs ys.
Proof.
  revert p xs ys ns. induction fuel as [|k IH];intros p xs ys ns E;[contradiction|].
  destruct p;cbn [traces] in E.
  - destruct E as [E|[]]. inversion E. constructor.
  - destruct xs;[contradiction|]. destruct in_dec;[|contradiction].
    destruct E as [E|[]]. inversion E;subst. constructor;auto.
  - apply in_map_iff in E as [[z path] [H E]]. inversion H;subst. constructor. eapply IH;eauto.
  - apply in_app_or in E as [L|R];[apply Left|apply Right];eapply IH;eauto.
  - apply in_flat_map in E as [[z path] [L R]]. apply in_map_iff in R as [[w rest] [H R]].
    inversion H;subst. eapply Pair;eapply IH;eauto.
  - destruct E as [E|E];[inversion E;constructor|].
    apply in_flat_map in E as [[z path] [L R]]. apply in_map_iff in R as [[w rest] [H R]].
    inversion H;subst. eapply More;eapply IH;eauto.
Qed.
Definition featureSource :=
"type Die is int[1..6];
type Color is enum { red @weight(2), blue, };
type Code is string[len: 2, pattern: /^[A-Z]{2}$/];
type Even is int[0..10 step 2] where { value % 2 == 0 };
type Tag is struct { value: int; } @expires(1min);
fn main() {
    let data: array<int> = [1, 2];
    let code: Code = ""AZ"";
    let tag: Tag = { value: data[1] };
    let p: rational = odds { let n: Die = ?Die; n + ?Die == 7 };
    print(tag.value, p, Color::size, Color.red, Even::max, code);
}".
Definition projectSource :=
"use dep::math as math;
pub type Point is struct { pub x: int; y: int; };
pub fn main() { print(1); }
test fn smoke() { assert(true); }".
Definition coreCorpus := [attackSource;pet;featureSource].
Definition corpus := coreCorpus ++ [projectSource].
Definition productionTrace s :=
  match scanFile s with
  | None => []
  | Some xs => flat_map (fun p => match fst p with [] => snd p | _ => [] end)
      (traces 120 (Link "program") (map terminals xs)) end.
Definition coverage := flat_map productionTrace corpus.
Definition covers names := let hit := coverage in forallb (fun x => existsb (String.eqb x) hit) names.
Example corpus_accepted : forallb (Modules.typeCheck 120) coreCorpus = true.
Proof. vm_compute. reflexivity. Qed.
Theorem corpus_safe : forall s, In s coreCorpus -> Modules.fileSafe 120 s.
Proof.
  intros s I. apply Modules.typecheck_sound. exact (proj1 (forallb_forall _ _) corpus_accepted s I).
Qed.
