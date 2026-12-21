(* A call consumes the actual arguments in source order. Older
   intermediate values are the caller's private continuation. *)
From Coq Require Import List Arith Lia.
Require Import DraftEffects.
Import ListNotations.
Section Calls.
Variable V : Type.
Variable restrictions : V -> list limit.
Variable now : nat.
Definition current v := liveAt now (restrictions v).
Inductive entryDecision :=
| EnterBody (arguments suspended:list V)
| LateArgument | MalformedCall.
Inductive entering (arity count:nat) (stack:list V) : entryDecision -> Prop :=
| DispatchOk args saved :
    arity = count -> length args = count -> stack = rev args ++ saved ->
    Forall current args -> entering arity count stack (EnterBody args saved)
| DispatchLate args saved :
    arity = count -> length args = count -> stack = rev args ++ saved ->
    ~ Forall current args -> entering arity count stack LateArgument
| DispatchWrong : (arity <> count \/ length stack < count) ->
    entering arity count stack MalformedCall.
Variable C : Type.
Inductive exitDecision :=
| Finish (v:V) | Restore (context:C) (values:list V) (rest:list (C*list V))
| LateResult | MalformedResult.
Inductive exiting (stack:list V) (frames:list (C*list V)) : exitDecision -> Prop :=
| DoneOk p : stack = [p] -> current p -> frames = [] -> exiting stack frames (Finish p)
| ResumeOk p c saved cs : stack = [p] -> current p -> frames = (c,saved)::cs ->
    exiting stack frames (Restore c (p::saved) cs)
| ReturnLate p : stack = [p] -> ~current p -> exiting stack frames LateResult
| ReturnWrong : length stack <> 1 -> exiting stack frames MalformedResult.
End Calls.
Arguments EnterBody {V}.
Arguments LateArgument {V}.
Arguments MalformedCall {V}.
Arguments Finish {V C}.
Arguments Restore {V C}.
Arguments LateResult {V C}.
Arguments MalformedResult {V C}.
