(* Operational semantics of resolved syntax. Control consists of syntax
   still to visit and evaluation contexts. Looking for the next redex
   takes no language time. There is no bytecode or call address here. *)
From Coq Require Import List Arith Bool ZArith Lia.
Require Import Kakoi Domains Effects Paths Runtime FamilyCheck Actions Calls Language.
Import ListNotations.
Set Implicit Arguments.

Inductive contextItem :=
| Visit (e:expression) | Execute (s:statement)
| Actuals (args:arguments)
| Primitive (op:instruction)
| DecideExpr (yes no:expression)
| DecideStmt (yes no:statement)
| FinishWrite (x:nat) (op:unary)
| Enter (name count:nat).
Definition work := list contextItem.
Inductive event :=
| Perform (op:instruction) (k:work)
| Decide (yes no:work)
| Inspect (x:nat) (test:Sets.pred datum) (yes no:work)
| Dispatch (name count:nat) (k:work)
| UnfoldBody (f:unit -> statement) (k:work)
| Leave.
Definition see (b:bool) (k:work) := if b then Primitive ObserveTop::k else k.
Definition invalid x k := Primitive Drop::Primitive (Invalidate x)::k.
Definition valid x op k := Primitive (Unary op)::Primitive (WriteTo x [])::k.

Fixpoint focus (e:expression) (k:work) : event :=
  match e with
  | Literal v => Perform (Push v) k
  | ReadVar x => Perform (Peek x) k
  | ViewVar x => Perform (Borrow x) k
  | TransferVar x => Perform (Take x) k
  | Selected x i => Perform (CheckReceiver x) (Visit i::Primitive ObserveTop::Primitive (IndexAt x)::k)
  | Apply u a => focus a (see (readsUnary u) (Primitive (Unary u)::k))
  | Combine op a b => focus a (see (readsLeft op)
       (Visit b::see (readsRight op) (Primitive (Binary op)::see (readsResult op) k)))
  | Choose g y n => focus g (Primitive ObserveTop::DecideExpr y n::k)
  | CallNamed id NoArgs => Dispatch id 0 k
  | CallNamed id (More a es) => focus a (Actuals es::Enter id (S (arity es))::k)
  | RandomRepair p g a => focus a (Primitive (RandomFix p g)::k)
  | GenerateValue g => Perform (Generate g) k
  | Draw xs => Perform (Sample xs) k
  | Odds t => Perform (Probability t) k
  | Decorated rs a => focus a (Primitive (Decorate rs)::k)
  | Observed a => focus a (Primitive ObserveTop::k)
  | RoutePending rs rules a => focus a (Primitive (ChangeTag rs (fun _ => true) rules)::k)
  | EnterFamily rs test rules a => focus a (Primitive (FirstTag rs test rules)::k)
  | FamilyUpdate rs test rules sub a b => focus a
      (Primitive ObserveTop::Visit b::Primitive ObserveTop::Primitive (OffsetTag sub)::
       Primitive (ChangeTag rs test rules)::k)
  end.
Fixpoint focusStmt (s:statement) (k:work) : option event :=
  match s with
  | Skip => None
  | Sequence a b =>
      match focusStmt a (Execute b::k) with Some r => Some r | None => focusStmt b k end
  | Result e => Some (focus e [])
  | Eval e => Some (focus e (Primitive Drop::k))
  | PutWith x rs e => Some (focus e (Primitive (WriteTo x rs)::k))
  | ResolveWrite x e test op => Some (focus e (Primitive (CheckDeath test)::FinishWrite x op::k))
  | Kill x => Some (Perform (Invalidate x) k)
  | Branch g y n => Some (focus g (Primitive ObserveTop::DecideStmt y n::k))
  | MemberGuard x p y n => Some (Inspect x p (Execute y::k) (Execute n::k))
  | Display render NoArgs => Some (Perform (Line render 0) k)
  | Display render (More a es) => Some (focus a (Primitive ObserveTop::Actuals (observeArgs es)::
                                        Primitive (Line render (S (arity es)))::k))
  | LeaveScope i => Some (Perform (ReleaseFrom i) k)
  | Deferred f => Some (UnfoldBody f k) end.
Fixpoint next (ks:work) : event :=
  match ks with
  | [] => Leave
  | Visit e::k => focus e k
  | Execute s::k => match focusStmt s k with None => next k | Some r => r end
  | Actuals NoArgs::k => next k
  | Actuals (More a es)::k => focus a (Actuals es::k)
  | Primitive op::k => Perform op k
  | Enter id n::k => Dispatch id n k
  | DecideExpr a b::k => Decide (Visit a::k) (Visit b::k)
  | DecideStmt a b::k => Decide (Execute a::k) (Execute b::k)
  | FinishWrite i u::k => Decide (invalid i k) (valid i u k) end.

Record caller := Caller { env:Runtime.locals; operands:stack; resumeAt:work }.
Inductive status :=
| Active (k:work) (m:Runtime.locals) (vs:stack) (cs:list caller)
| Done (v:item) | Error (f:fault) | Undefined.
Record state := State { control:status; memory:world }.
Definition lookupName (M:module) id := find (fun f => Nat.eqb id (name f)) M.
Definition bindParameters (args:stack) : Runtime.locals := fun i =>
  match nth_error args i with Some p => Occupied (installed p) | None => Vacant end.
Definition start M id w :=
  State (match lookupName M id with
    | Some f => Active [Execute (implementation f)] (bindParameters []) [] []
    | None => Undefined end) w.
Definition proceed r m vs cs w :=
  let bad := State Undefined w in let expired := State (Error DeadlineReached) w in
  match r with
  | Perform op k =>
    match stepOp op (Frame m vs w) with
    | ok (Frame store values t) => State (Active k store values cs) t
    | fail e => State (Error e) w | stuck => bad end
  | UnfoldBody f k => State (Active (Execute (f tt)::k) m vs cs) w
  | Leave => match vs with
    | [p] => if alive w p then
      match cs with
      | [] => State (Done p) w
      | Caller store saved k::rest => State (Active k store (p::saved) rest) w end
      else expired
    | _ => bad end
  | Decide y n => match vs with
    | p::tail => if alive w p then match content p with
      | Truth b => State (Active (if b then y else n) m tail cs) w
      | _ => bad end else expired
    | _ => bad end
  | Inspect x test y n => match m x with
    | Occupied v => match observe w v with
      | ok (p,t) => match test (content p) with
        | Some b => State (Active (if b then y else n) m vs cs) t
        | None => State (Error PredicateFailed) t end
      | fail e => State (Error e) w | stuck => bad end
    | _ => bad end
  | Dispatch _ _ _ => bad (* handled by invoke below *) end.
Definition takeStep M r m vs cs w :=
  match r with
  | Dispatch id n k =>
    match lookupName M id with
    | Some f => if Nat.eqb n (length (inputs f)) && (n <=? length vs) then
        let actual := rev (firstn n vs) in
        if forallb (alive w) actual then
          State (Active [Execute (implementation f)] (bindParameters actual) []
            (Caller m (skipn n vs) k::cs)) w
        else State (Error DeadlineReached) w
      else State Undefined w
    | None => State Undefined w end
  | _ => proceed r m vs cs w end.
Definition directStep M dt a :=
  match control a with
  | Active k m vs cs => takeStep M (next k) m vs cs (elapse (memory a) dt)
  | _ => a end.
Fixpoint interpret M ds a :=
  match ds with [] => a | n::tail => interpret M tail (directStep M n a) end.
Definition direct M main w ds := interpret M ds (start M main w).
