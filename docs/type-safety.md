# Type safety of Kakoi

**Proof status.** Coq verifies a source fragment and a larger calculus of resolved operations. The proofs establish different guarantees. The transfer to the entire [Draft 0.1 specification](language-specification.md) remains open. The reference revision is [3bfddd4](https://github.com/Saku0512/Kakoi/blob/3bfddd4b6b082222bf9952d63c88afa31ca255a4/docs/language-specification.md).

| Result | Guarantee | Formal statement |
| --- | --- | --- |
| Integer assignment fragment | Every accepted statement sequence terminates with a valid memory. Every prefix has the same property. | `Source.source_safety`, `Source.prefix_safe` |
| Resolved calculus | Every reachable configuration can halt, take a step or report a specified failure. All stored payloads satisfy their declarations. | `progress`, `preservation`, `type_safety` |
| Closed integer intervals | Wrap, clamp, bounce and valid constant reset always produce an in-range value. | `Intervals.builtins_total` |
| Explicit moves, states and guards | A move vacates the source. Terminal slots stay terminal. Successful guard charges exactly account for the budget spent. | `move_exclusive`, `no_revival`, `conservation` |
| Transition routing | A successful route satisfies the selected member and family checks. Disjoint domains imply a unique tag. | `Families.route_safe`, `Families.unique_tag` |
| General source language | A conditional transfer theorem identifies the remaining simulation obligations. | `transfer` |

All names refer to [Kakoi.v](../proofs/Kakoi.v). The executable definitions and their proofs are in the same file. The sections below give the mathematical argument and its scope.

## Reproduce the proofs

Use Coq 8.20.1 with its standard library. From the repository root run

```sh
sh proofs/check.sh
```

The [script](../proofs/check.sh) compiles a clean copy, checks the assumptions of each listed result and runs `coqchk` over the resulting module. It returns a nonzero status on failure. The checked development uses no admitted lemmas, extra axioms or external solver. A theorem can be closed in Coq while still having explicit premises. For example, `transfer` quantifies over a simulation proof. An empty assumption report does not supply that proof for Kakoi.

## Why the invariant distinguishes pending results

```text
type Hour = int[0..23] @wrap
var h: Hour = 23
h += 1
```

At the addition the mathematical value is 24. The carried name is still `Hour`. The write normalizes the value to 0. The assertion that every intermediate integer belongs to the domain of its carried name is therefore false. The proof keeps the name, the possible results of an expression and the allowed stored values separate. See [finalization contexts](language-specification.md#when-a-value-becomes-final).

`Intervals.clock_typed` proves the typing derivation. `Intervals.pending_24` computes the intermediate result. `Intervals.clock_runs` evaluates both writes and proves that address zero contains 0 at termination.

## 1. A direct theorem for integer assignments

### Syntax and static judgment

`Source` works after identifier resolution. The initial environment contains initialized integer bindings. The fragment supports integer constants, variables, unary negation, addition, subtraction, `base`, and finite sequences of assignments. An update such as `h += 1` in this fragment is represented by `h = h + 1`. There are no effectful right-hand sides or lifetime annotations here.

A declaration at address $x$ supplies an optional nominal identity, a closed interval $[L_x,U_x]$, a policy and a mutability flag. Let $\Gamma$ denote this layout and $m$ a memory mapping addresses to mathematical integers. Define

$$
\mathcal I_\Gamma(m) \iff \forall x,\ L_x \le m(x) \le U_x.
$$

`Source.organized` requires nonempty intervals, valid reset constants and agreement of bounds and policy among addresses sharing a nominal identity. The theorem takes this condition on the initial declarations as a premise. There is no proof obligation about future stores in that premise.

Write $\Gamma \vdash e \Rightarrow (n,[a,b])$ when `infer` returns that name and those bounds. A literal has singleton bounds and no name. A variable gets its declared bounds. `base` removes the name while leaving the bounds unchanged. Negation maps $[a,b]$ to $[-b,-a]$. For operands bounded by $[a,b]$ and $[c,d]$ the two binary rules infer

$$
[a,b]+[c,d]=[a+c,b+d],\qquad
[a,b]-[c,d]=[a-d,b-c].
$$

The name join preserves the only name or the common name, and fails on distinct names. A write requires a mutable destination. Its source must be unnamed or have the destination's identity. A strict write additionally requires $L_x \le a$ and $b \le U_x$.

### Theorem and proof

For every layout, initial memory and finite statement list $p$,

$$
\operatorname{organized}(\Gamma) \land \mathcal I_\Gamma(m)
\land \operatorname{check}(\Gamma,p)=\mathrm{true}
\ \Longrightarrow\
\exists m'.\ \operatorname{run}(\Gamma,m,p)=\operatorname{Some}(m')
\land \mathcal I_\Gamma(m').
$$

1. **Inference soundness.** Induct on the expression tree. Literal and variable cases follow from equality and $\mathcal I$. Negation reverses the inequalities. Addition adds lower and upper bounds separately. Subtraction subtracts the upper bound of the right operand from the lower bound of the left, and conversely for the upper bound. Removing the name leaves the value unchanged. This proves `Source.inference_sound`.
2. **One assignment.** `Source.adjust_sound` applies the interval result below. In the strict case, interval containment rules out the failing evaluation branch. A correction returns an in-range value. Functional update changes only $x$, so the old invariant proves every other case. `Source.assignment_safe` also proves mutability and nominal compatibility for the accepted write.
3. **A list of assignments.** Induct on its length. The empty list returns $m$. For a nonempty list the checker accepts the head and the tail. Apply step 2 and instantiate the induction hypothesis at the resulting memory. This proves `Source.source_safety`. Acceptance distributes over concatenation, giving `Source.prefix_safe` for every prefix.

The evaluator calls neither `infer` nor `check`. A strict out-of-range candidate returns `None`. Thus successful execution is a property of accepted programs that needs proof. The examples include two ticks from 23, a rejected strict overflow, a rejected mixed-name sum and an accepted explicit conversion.

### Totality of the integer policies

Let $L \le U$ and $x \in \mathbb Z$. The policy is consulted only when $x$ is outside the interval.

- **Wrap.** Put $w=U-L+1>0$. Euclidean modulus gives $0\le (x-L)\bmod w <w$. Adding $L$ gives a result between $L$ and $U$, including for negative inputs. This modulus differs from the language's truncating remainder.
- **Clamp.** $\max(L,\min(U,x))$ lies between $L$ and $U$.
- **Bounce.** Put $d=U-L$. For $d=0$ return $L$. Otherwise $r=(x-L)\bmod(2d)$ satisfies $0\le r<2d$. If $r\le d$ the smaller term is $r$. Otherwise it is $2d-r$. In either case $0\le\min(r,2d-r)\le d$.
- **Respawn.** The declaration supplies a constant $c$ with $L\le c\le U$.

`Intervals.builtins_total` quantifies over arbitrary-precision integers. It proves existence of a successful result as well as its bounds. The generic correction theorem below allows a checked failure for an invalid custom result.

## 2. Safety of the resolved calculus

This second model works with an explicit control graph, storage and permission operations. Its typing rules are inductive propositions. It is independent of the integer checker in section 1. The development does not assume an equivalence between the two models.

### State and expressions

A configuration $q=(s,b,c)$ consists of a store, a bank of natural-number credits and a command. A declaration $D$ has a name, shape predicate, partial membership decision and mutability bit. Its stored-value interpretation is

$$
V_D(v) \iff \operatorname{shape}_D(v)
\land \operatorname{accepts}_D(v)=\operatorname{Some}(\mathrm{true}).
$$

Here `None` from a membership decision is a failed predicate evaluation. A negative decision is `Some false`. A correction can handle the latter. It cannot turn a failed check into a successful one.

The auxiliary map $K$ assigns a status to each address. The judgment $G,K \models s$ means that each address has the corresponding cell form. Live and expired cells contain payloads satisfying $V_{G(x)}$. Moved, dead and empty locations contain no payload. Empty represents an unused slot. Both the evaluator and store use ordinary untyped data. The evaluator never inspects $K$ or a typing derivation.

Let $G,K \vdash e : (n,A)$ denote `typing`. The predicate $A$ bounds possible successful results. It may describe an intermediate value outside the domain of $n$. Weakening may enlarge $A$ but cannot change $n$. The expression grammar covers literals, loads, integer arithmetic, conjunction, conditional choice, array construction and indexing, `base`, membership and explicit finalization. Conditional choice is an internal expression. The array constructor carries a component name.

Define $\mathrm{Safe}(A,r)$ by cases.

| Result | Meaning | Required proposition |
| --- | --- | --- |
| `ok v` | Normal result | $A(v)$ |
| `fail f` | Specific checked failure | True |
| `stuck` | Undefined operation | False |

Failure reasons are zero divisor, bad index, failed predicate, failed correction, permission denial and expiry. The evaluator separately constructs `stuck` for an invalid operand shape, a non-live load or a strict rejection. `unchecked_access` and `unchecked_strict` demonstrate reachable undefined operations when typing premises are removed.

**Expression lemma.** If $G,K \vdash e : (n,A)$ and $G,K \models s$ then $\mathrm{Safe}(A,\operatorname{eval}(s,e))$.

*Proof.* Induct on the typing derivation. The load case uses `live_lookup`. The arithmetic rules use the two integer witnesses, or the exact image of successful operand pairs. A zero divisor yields a specified failure. Conjunction uses the left boolean to decide whether to invoke the right induction hypothesis. Array construction extends a `Forall` proof. Successful indexing obtains the element predicate from that proof using `nth_error_In`. The conditional uses the induction hypothesis for the chosen branch. Membership returns a boolean or a predicate failure. Removing a name preserves the payload. Weakening uses predicate inclusion.

The cast case uses `finish_safe`. The typing premise `admissible` demands the correct input shape. A strict destination additionally requires proof of acceptance for every value in the inferred domain. A corrective action must preserve the base shape when it supplies a replacement. Its output may violate the destination constraint. The evaluator checks that constraint again before exposing the result. This last check is why the preservation argument does not have to assume that custom actions always succeed. `guarded_strict` separately proves that successful membership justifies a strict write of the **same** compatible payload. ∎

### Progress, preservation and arbitrary finite execution

A block table $P$ is linked under $G,\Lambda$ when each block checks at its declared entry status map $\Lambda(pc)$. Define

$$
\mathrm{WF}(q) \iff \exists K.\ (G,K \models s)
\land \operatorname{checks}(G,\Lambda,K,c).
$$

The one-step function `next` takes a clock reading. Write $q\to q'$ for a successful step at some reading. A halted command has no successor. A checked failure is an explicit terminal outcome. The proofs hold at every supplied reading.

**Progress.** In a linked program, every well-formed configuration is halted, takes a successful step or returns a checked failure.

**Preservation.** In a linked program, $\mathrm{WF}(q)$ and $q\to q'$ imply $\mathrm{WF}(q')$ and $b'(i)\le b(i)$ for every counter identity $i$.

*Proof.* Case analysis on the command typing derivation proves both results together in `step_safety`.

| Command | Reason |
| --- | --- |
| Halt or jump | Halt is terminal. A jump uses the linked target's entry judgment with the unchanged store. |
| Branch | Expression safety gives a boolean or a checked failure. Both continuations check at the current status map. |
| Write | The destination cast produces a valid payload or a checked failure. `store_update` changes just the target slot and its status. |
| Move | The source is live and the distinct destination is empty or eligible for reinitialization. Inclusion of the two stored-value predicates validates the transferred payload. Two functional updates vacate the source and fill the destination. |
| Kill or expire | Only a live slot can make this transition. Killing releases the payload. Expiry keeps a valid but inaccessible payload. |
| Guard | Expiry and availability are checked before charging. Success changes only the credit bank. |

**Type safety.** For every linked program and well-formed initial configuration $q_0$,

$$
q_0\to^*q \Longrightarrow
\begin{cases}
\forall t.\ \operatorname{next}(G,P,t,q)\ne\operatorname{Some}(\mathrm{stuck}),\\
\forall x,v.\ \operatorname{stored}(s(x),v)\Rightarrow V_{G(x)}(v),\\
\forall i.\ b(i)\le b_0(i).
\end{cases}
$$

*Proof.* Induct on the finite reachability derivation. Zero steps preserve the initial judgment. The successor case uses preservation and transitivity of the credit order. At the endpoint use progress and `stored_valid`. `from_empty` constructs the initial store judgment for an all-empty layout. This argument covers every finite prefix of an infinite run. It makes no termination claim about jumps. ∎

### Ownership, permissions and routing

`move_exclusive` proves that after a successful move the destination owns the old payload, the source cell is moved and an attempted direct load there would be stuck. The typing rules exclude such a load until reinitialization. `no_revival` proves that a dead or expired cell remains unchanged throughout every well-typed continuation in the same layout.

For a history $h$ of successful commands, let $N_i(h)$ count guards requesting identity $i$, counting duplicate entries inside a single guard only once. The proof of `one_debit` inspects one successful step. Induction on the history then gives `conservation`,

$$
b_0(i) = N_i(h) + b_h(i).
$$

Because credits are natural numbers, $N_i(h)\le b_0(i)$. A failed guard has no successor and performs no debit. `deadline_equality` checks the boundary case $t=d$. These claims concern **explicitly requested** identities. The model does not compute the required guards from every source-level path. Omitting a guard could leave a well-typed machine command, so the equation alone cannot establish the complete source-level `@uses` discipline.

`Families.resolve` is a separate bounded routing function. Each forward edge keeps the original candidate and consumes one unit of traversal fuel. A repeated visit or an exhausted bound fails. Every successful exit passes both membership tests in `Families.commit`. Induction on the fuel proves `route_safe`. Pairwise disjointness then proves `unique_tag`. The lemma proves safety for any fuel. It does not certify graph construction, a sufficient fuel bound or activation of member lifetimes.

## 3. What would transfer to the entire draft

`transfer` quantifies over a source step relation, a predicate for erroneous source states and a relation $R$ between source and machine configurations. For an accepted source program there are three obligations.

1. **Initialization.** Produce a linked machine program and a well-formed initial configuration $q_0$ with $R(s_0,q_0)$.
2. **Simulation.** If $R(s,q)$ and $s\to_S s'$, exhibit a finite machine execution $q\to^*q'$ with $R(s',q')$.
3. **Error reflection.** If $R(s,q)$ and $s$ has a source type error, exhibit a time at which $q$ steps to `stuck`. Specified failures must be distinguished from type errors.

*Proof of the conditional result.* Induct on source reachability and compose the simulated finite executions. Error reflection at the final related state would contradict `type_safety`. Thus no reachable source state satisfies the error predicate whenever the three premises hold. ∎

The file proves this implication. A full instantiation for Draft 0.1 is still missing. In particular, the following boundaries matter when interpreting the result.

| Part of Draft 0.1 | Evidence established here | Obligations still open |
| --- | --- | --- |
| Syntax and checking | Resolved slots, integer inference, nominal joins and explicit conversions | Parsing, name resolution, declaration validity, all control-flow proofs and elaboration |
| Values and constraints | Shape predicates, abstract membership decisions, integers, booleans, array elements | Correct implementations of predicates, records, Unicode, regex, floating point, rationals, sets and the remaining operators |
| Execution | Explicit branches, jumps, writes and moves | Function frames, argument and return effects, loop elaboration, output, diagnostic order and all source evaluation contexts |
| Lifetimes | Explicit slots, guard accounting, terminal states | Derivation of restrictions, implicit borrows, component sharing, atomic replacement, clock propagation and guard placement |
| Sampling and transitions | Checked replacement and a separate routing result | Distribution correctness, `odds`, family construction and integration with ownership and writes |

The [draft](language-specification.md) is written in prose and EBNF. The machine theorem and the direct fragment theorem do not establish that an arbitrary implementation accepts exactly the intended programs, or that every valid `.koi` file has a verified translation.
