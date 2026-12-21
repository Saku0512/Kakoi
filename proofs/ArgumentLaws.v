(* Arguments and contextual array elements must meet all prior writes
   before a later location can issue a diagnostic. *)
From Coq Require Import List String Arith.
Require Import Kakoi Scanning ModuleCheck Schema Values Verdicts Aggregates Expressions.
Import ListNotations.
Open Scope string_scope.
Open Scope list_scope.
Open Scope nat_scope.
Inductive argumentJudgment : fields -> list expr -> diagnosed actuals -> Prop :=
| NoArguments : argumentJudgment [] [] (Accepted Nil)
| TooMany a more : argumentJudgment [] (a::more) (refusal WrongArity)
| TooFew p ps : argumentJudgment (p::ps) [] (refusal WrongArity)
| BadArgument name t ps a more d :
    checkWrite false t a = Rejected d ->
    argumentJudgment ((name,t)::ps) (a::more) (Rejected (pushSite (ParameterSite name) d))
| LaterArgument name t ps a more v d :
    checkWrite false t a = Accepted v -> argumentJudgment ps more (Rejected d) ->
    argumentJudgment ((name,t)::ps) (a::more) (Rejected d)
| AllArguments name t ps a more v es :
    checkWrite false t a = Accepted v -> argumentJudgment ps more (Accepted es) ->
    argumentJudgment ((name,t)::ps) (a::more) (Accepted (Arg (tree v) es)).
Theorem arguments_exact ps xs r :
  parametersFor ps xs = r <-> argumentJudgment ps xs r.
Proof.
  split.
  - intros <-. revert xs. induction ps as [|[name t] ps IH];intros [|a tail];try constructor.
    cbn [parametersFor]. destruct (checkWrite false t a) as [v|d] eqn:E;[|now constructor].
    cbn [withinSite]. specialize (IH tail). destruct (parametersFor ps tail);
      [eapply AllArguments|eapply LaterArgument];eauto.
  - induction 1;try destruct p;cbn [parametersFor];try reflexivity;rewrite H;cbn [withinSite];
      try rewrite IHargumentJudgment;reflexivity.
Qed.
Theorem missing_parameter n parse name t ps ts :
  typedArguments (S n) parse ((name,t)::ps) (Mark ")"::ts) = refusal WrongArity.
Proof. reflexivity. Qed.
Theorem array_success d i xs vs :
  arrayWrites d i xs = Accepted vs <->
  Forall2 (fun a v => checkWrite false d a = Accepted v) xs vs.
Proof.
  split.
  - revert vs i. induction xs as [|a xs IH];intros vs i H;cbn [arrayWrites] in H.
    + inversion H;constructor.
    + destruct (checkWrite false d a) as [v|] eqn:V;[|discriminate].
      cbn [withinSite] in H. destruct (arrayWrites _ _ _) eqn:T;inversion H;subst.
      constructor;[exact V|eapply IH;exact T].
  - intro H. revert i. induction H;intros i;cbn [arrayWrites];[reflexivity|].
    now rewrite H;cbn [withinSite];rewrite IHForall2.
Qed.
Theorem array_first_failure d i xs e :
  arrayWrites d i xs = Rejected e <->
  exists before a after vs issue,
    xs = before ++ a::after /\
    Forall2 (fun x v => checkWrite false d x = Accepted v) before vs /\
    checkWrite false d a = Rejected issue /\ e = pushSite (ElementSite (i + List.length before)) issue.
Proof.
  split.
  - revert i. induction xs as [|a xs IH];intros i H;cbn [arrayWrites] in H;[discriminate|].
    destruct (checkWrite false d a) as [v|issue] eqn:E;cbn [withinSite] in H.
    + destruct (arrayWrites _ _ _) eqn:T;inversion H;subst.
      destruct (IH _ T) as [b [x [r [vs [err [R [L [X I]]]]]]]].
      exists (a::b),x,r,(v::vs),err. split;[now rewrite R|].
      split;[constructor;assumption|]. cbn. now rewrite Nat.add_succ_r.
    + inversion H;subst. exists [],a,xs,[],issue. cbn. rewrite Nat.add_0_r. auto.
  - intros [b [a [r [vs [issue [-> [F [V ->]]]]]]]]. revert i.
    induction F;intros i;cbn [List.app arrayWrites List.length].
    + now rewrite V,Nat.add_0_r.
    + rewrite H,Nat.add_succ_r. now rewrite (IHF (S i)).
Qed.
