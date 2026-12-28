# Type safety of Kakoi

**Proof status.** Coq characterizes [acceptance and rejection](#source-judgments-at-a-fixed-depth) at a fixed recognition depth. It proves [soundness for accepted files](../proofs/Modules.v), [equivalence of two resolved typing judgments](../proofs/Judgments.v) and [agreement of direct and compiled execution](../proofs/Correspondence.v). [Independent rules](#independent-rules-and-their-correspondence-proofs) now cover parts of all five areas. [A source example](#why-proof-capabilities-matter) shows why an equivalence theorem must specify the available proof capabilities. The module prefix `Draft` and the grammar identifier `draft` are retained for compatibility with existing Coq imports and proofs. The [v0.3.0 interface](#checking-v030) distinguishes executable and fragment checks, exposes byte locations and supports a rank limit. Full source correspondence remains open. The tests exercise every named EBNF production and check all four complete examples from the specification. The [scope of the result](#7-scope-of-the-result) explains which semantic conformance claims remain open.

The checker produces a resolved module. [Language.v](../proofs/Language.v) compiles its typed expressions, statements and calls, and [Scheduling.v](../proofs/Scheduling.v) proves safety for every finite schedule, including expiry while a caller is suspended. [SourceFiles.v](../proofs/SourceFiles.v) separately handles restricted integer programs with write limits and declaration fragments.

| Entry point | Input and guarantee | Code |
| --- | --- | --- |
| `executable_exact`, `fragment_input_exact`, `executable_failure_exact` | Characterize acceptance in both modes and negative executable results after the front-end checks. | [CheckingLaws.v](../proofs/CheckingLaws.v) |
| `rank_order_exact`, `progression_exact` | Relate binary traversal to successive ranks and the closed sum to the actual interval selector. | [DecisionBridge.v](../proofs/DecisionBridge.v) |
| `Modules.typecheck_sound`, `source_certificate`, `program_sound` | Successful checking supplies a safe executable module. The same input has an EBNF derivation. | [Modules.v](../proofs/Modules.v) |
| `source_derivation_exact`, `failure_derivation_exact` | Characterize the resolved output and the first diagnostic, with shared scanning and elaboration operations. | [SourceLaws.v](../proofs/SourceLaws.v), [FailureLaws.v](../proofs/FailureLaws.v) |
| `strict_write_exact`, `strict_constant_exact` | Relate strict integer writes to inclusion, disjointness and partial overlap. | [WriteLaws.v](../proofs/WriteLaws.v) |
| `concrete_write_exact`, `lottery_write_exact` | Distinguish failed predicates from violations and reason about every ticket in a finite draw. | [TicketLaws.v](../proofs/TicketLaws.v) |
| `rejection_exact`, `diagnostic_iff` | Every refusal gives one diagnostic. The reporting interface returns precisely the issues in the negative judgment. | [Diagnostics.v](../proofs/Diagnostics.v), [FailureLaws.v](../proofs/FailureLaws.v) |
| `OddsLaws.odds_exact` | The resolved event calculation succeeds exactly for the derived normalized trees and returns the sum of true path masses. | [OddsLaws.v](../proofs/OddsLaws.v) |
| `terms_exact`, `body_exact`, `module_exact` | The executable checker accepts precisely the declaratively typable resolved terms, bodies and modules. | [Judgments.v](../proofs/Judgments.v) |
| `direct_correct`, `trace_agreement`, `checker_agreement` | Each finite schedule produces equal observations in the direct and compiled evaluators. The file theorem includes the resolver and permission premises. | [Correspondence.v](../proofs/Correspondence.v) |
| `infer_sound`, `flow_sound`, `module_sound` | Verify expression types, function signatures, local storage and control flow before erasing annotations. | [ModuleCheck.v](../proofs/ModuleCheck.v) |
| `attack_safe`, `attack_file_safe` | Derive safety for the exact source of the example in [Statements](language-specification.md#statements). | [Attack.v](../proofs/Attack.v) |
| `first_safe`, `first_terminates` | Prove safety and normal execution of the opening program in [Source and execution](language-specification.md#source-and-execution) from its source text. | [SpecProgram.v](../proofs/SpecProgram.v) |
| `Bindings.typecheck_sound`, `checked_source`, `constructed`, `body_checked` | Derive typing, storage and execution invariants from a successful check of a scalar binding file. | [Bindings.v](../proofs/Bindings.v) |
| `recognized_file`, `depth_sufficient`, `source_match` | Connect a byte string to the EBNF, scalar literal types and regular-language membership. | [Scanning.v](../proofs/Scanning.v), [Escapes.v](../proofs/Escapes.v) |
| `decimal_conversion`, `round_spec`, `global_nearest` | Round an exact scaled magnitude over the binary64 grid and characterize overflow. | [Literals.v](../proofs/Literals.v), [Binary64.v](../proofs/Binary64.v) |
| `file_safety`, `function_file_safe`, `family_file_safe` | Check a source string as a single-cell interval program, a conditional function or a family bundle. The three entry points have different result guarantees. | [SourceFiles.v](../proofs/SourceFiles.v) |
| `compile_expression`, `compile_statement`, `module_links` | Source derivations yield typed stack code for every defined function, including recursive calls. | [Language.v](../proofs/Language.v) |
| `preservation`, `every_prefix` | Each step preserves active and suspended frames or stops with a typed result or a diagnostic. | [Calls.v](../proofs/Calls.v) |
| `instruction_preservation`, `registers_preserved` | Instructions preserve the operand types, declared register domains and shared resource invariant. | [Actions.v](../proofs/Actions.v) |
| `atomic_declaration_write`, `expired_cannot_be_replaced` | Replacement stages new restrictions, charges old write identities and respects expiry. | [Runtime.v](../proofs/Runtime.v) |
| `tokens_to_calls` | An accepted interval program lowers to a well-formed module whose instrumented exit exposes a value in range. | [Elaboration.v](../proofs/Elaboration.v) |
| `tokens_to_machine`, `prefix_from_tokens`, `quota_prefix` | A checked one-cell program preserves its interval. With a write quota, each successful replacement consumes exactly one credit. | [Surface.v](../proofs/Surface.v) |
| `function_tokens_safe`, `ungrouped_refines`, `binding_counts` | A checked conditional function cannot get stuck. Draw grouping and the outcome count of a uniform equality test have separate proofs. | [Forms.v](../proofs/Forms.v) |
| `loaded_connected`, `ordinary_untagged`, `activation_unique`, `transition_unique` | Checked integer families have connected routing graphs and unique tags on success. Ordinary unions cannot install a router. | [FamilyCheck.v](../proofs/FamilyCheck.v) |
| `Source.source_safety`, `Source.prefix_safe` | Accepted integer assignments terminate with valid memory after every prefix. | [Kakoi.v](../proofs/Kakoi.v) |
| `checker_to_machine` | The same checker implies safety via an explicit simulation with error reflection. | [Bridge.v](../proofs/Bridge.v) |
| `checked_execution` | A named scalar program accepted by the second checker compiles to stack code with the same outcome as direct evaluation. It cannot get stuck. | [Frontend.v](../proofs/Frontend.v) |
| `compiler_correct`, `compiled_safety`, `unbounded_safety` | Compiler correctness for every resolved expression and safety for typed ones, including recursive calls. | [Programs.v](../proofs/Programs.v) |
| `statements_safe` | Resolved statements with compiled subexpressions, branch selection, line events and inline calls with multiple arguments return the promised type or stop at a checked failure or depth cutoff. | [Statements.v](../proofs/Statements.v) |
| `pair_safe`, `unary_safe`, `Pattern.full_match` | Operation signatures preserve semantic domains. Matching agrees with the language of the parsed pattern. | [Domains.v](../proofs/Domains.v) |
| `weights_exact`, `odds_exact`, `ticket_law` | Exact path counts agree with enumeration. Ticket multiplicities match event weights. | [Probability.v](../proofs/Probability.v) |
| `auto_read`, `auto_move`, `atomic_write` | Loads and replacements compute charges from stored limits. | [Effects.v](../proofs/Effects.v) |
| `observation_exact`, `commit_atomic`, `no_extension` | Path reads exclude siblings, replacement charges outgoing paths atomically and cannot extend the effective lifetime. | [Paths.v](../proofs/Paths.v) |
| `compiled_selection`, `dynamic_charge` | Dynamic index expressions run on the stack machine. A successful traversal makes one final path observation after evaluating all indices. | [Selection.v](../proofs/Selection.v) |

[SyntaxExamples.v](../proofs/SyntaxExamples.v) checks positive and negative token streams, including the clock, the three-member `Pet` family and the one-half probability example. [Examples.v](../proofs/Examples.v) checks executable cases, including an untyped stack underflow, an ill-typed skipped branch, a recursive countdown, denied reads, a removed component, and suppression of a failed output line.

## Reproduce the proofs

The [shared Rust and Coq check](release.md#shared-checker-evidence) compares the primary diagnostic on byte-identical inputs. It records known differences separately.

Use Coq 8.20.1 with its standard library, Python 3.9 or later, a POSIX shell and awk. From the repository root run

```sh
sh proofs/check.sh
```

The audit reads every complete program in the specification. [source_input.py](../proofs/source_input.py) emits the original UTF-8 bytes as decimal numbers in a temporary Coq module. Coq proves safety for the [opening example](language-specification.md#source-and-execution), the [enum and shadowing example](language-specification.md#names-and-scope) and the [attack example](language-specification.md#statements). It checks that the [return and consumption example](language-specification.md#returning-values) parses and is rejected. Independent tests isolate its two exhausted reads. For the opening and attack examples, Coq also checks equality with the maintained source strings including comments, whitespace and the final LF.

To check another UTF-8 file, pass its path as the only argument.

```sh
sh proofs/check.sh path/to/program.koi
```

For an optional input, Coq prints `ModelReport.diagnose03 fromFile`. Acceptance supplies a unique resolved module satisfying `sourceDerivation`, absence of a diagnostic, `Modules.fileSafe` and `agreement`. The generated certificate includes `input_ready` for the default executable interface. A failed certification prints the diagnostic and exits unsuccessfully. A syntax failure at one depth does not establish failure at every depth. The [supported syntax](#checking-function-modules) and [diagnostic limitations](#diagnostic-results) apply.

The [script](../proofs/check.sh) checks that [Grammar.v](../proofs/Grammar.v) matches the specification, rejects unlisted proof files, compiles a clean copy, generates `Print Assumptions` commands for all top-level lemma, theorem, corollary and example declarations in the listed files, and runs `coqchk` over all listed modules. It returns a nonzero status on failure. The checked development uses no admitted lemmas, extra axioms or external solver. A theorem can be closed in Coq while still having explicit premises. For example, `transfer` quantifies over a simulation proof. An empty assumption report does not supply that proof for Kakoi.

## From tokens to checked execution

[grammar.py](../proofs/grammar.py) reads both EBNF blocks and generates 49 productions. Run `python3 proofs/grammar.py` after an intentional grammar edit. The generator is outside Coq. [Recognition.v](../proofs/Recognition.v) gives the EBNF operators a derivation relation and an executable recognizer. `recognize_sound` follows by induction on the search depth. `recognize_complete` shows that every finite derivation succeeds at all sufficiently large depths. Thus `full_input` characterizes complete consumption for some finite bound. A negative result at a fixed bound alone does not prove rejection at all depths. [GrammarTests.v](../proofs/GrammarTests.v) checks examples against the generated grammar.

A token can carry several legal terminal labels, including contextual keywords. Recognition does not choose a unique tree, resolve a context or construct the semantic program.

### Checking function modules

#### What the theorem checks

Every file goes through the same module checker. The older [scalar binding checker](#from-utf-8-to-mixed-scalar-bindings) is still available independently. It cannot bypass the module checks.

```coq
Theorem typecheck_sound depth source :
  typeCheck depth source = true -> fileSafe depth source.
```

[Modules.v](../proofs/Modules.v) also proves `source_certificate`. It supplies one chain of witnesses for a successful check. The source has a derivation in the generated grammar. Its declarations yield the signatures and bodies used by the resolver. The resolved functions pass the call and permission checks. Erasing those same functions gives the module used by the evaluator.

For every initial world, including every entropy stream, and every finite schedule, the compiled machine preserves its invariant, avoids `Stuck`, returns unit on normal completion of `main` and extends the initial shared state. A diagnostic such as division by an unknown zero divisor is a defined outcome. Neither termination nor freedom from runtime diagnostics follows.

#### Source judgments at a fixed depth

The checker returns either procedures or a structured issue. For every byte string and every choice of depth the following two equivalences hold.

```coq
Theorem source_derivation_exact n s fs :
  inspect n s = Accepted fs <-> sourceDerivation n s fs.
Theorem failure_derivation_exact n s e :
  inspect n s = Rejected e <-> rejectedAt n s e.
```

[SourceLaws.v](../proofs/SourceLaws.v) composes the positive judgments. [FailureLaws.v](../proofs/FailureLaws.v) requires every earlier stage to succeed before a later diagnostic can be derived. `derive_or_diagnose` states uniqueness of the resolved procedure list on success or a unique diagnostic with no successful derivation. `derives_safe` transfers a positive derivation to the program safety and execution agreement theorems.

| Stage | What the relation specifies | Shared inputs and operations |
| --- | --- | --- |
| [Recognition](../proofs/GrammarLaws.v) | UTF-8 decoding, legal tokens and a complete parse of height at most the supplied depth. Quantification over depths recovers the unbounded EBNF judgment. | The scanner's `walk`, terminal labels and generated grammar. |
| [Declarations](../proofs/DeclarationLaws.v) | A sequence of strictly growing rounds, unique type names, family obligations and a signature for every function. `type_rounds_exact` proves that one round per definition suffices for any successful derivation. | Declaration splitting, the individual resolution pass, family membership and signature reader. |
| [Bodies](../proofs/SourceLaws.v) | Source order, the incoming and outgoing scopes and layouts, continuation composition, return requirements and the first failing statement or function. | `nextStatement` and its nested block callback, including expression resolution. The block judgment uses `onAlternatives` on a failed continuation. The negative function rule uses `functionOf` and `primaryFailure` to prioritize candidate issues after failure. |
| [Permissions](../proofs/CreditLaws.v) | Inequalities for activated credits, branches, iterations and stored call results. A denial in the entry prefix is a finite sequence of deterministic operations and live Boolean choices ending in a refused operation. | The estimates `costFrom` and `spentBy`, extracted restrictions, the reachable deterministic prefix and the primitive machine step. |

These are statements about the checker at explicit boundaries. A shared operation can make the same mistake on both sides. For example, no proof here identifies every contextual token interpretation directly from the source text.

#### Equivalence after resolution

[Judgments.v](../proofs/Judgments.v) specifies expression typing by propositions over types, live slots, declared operator signatures and the callee table. A binary expression requires witnesses for its two operand types. A call requires derivations for arguments in parameter order. The proof of `terms_exact` eliminates those witnesses in both directions by mutual induction. A term has at most one type.

`validBody` tracks live and unavailable slots separately. It requires write permission, both branch derivations, a valid loop back edge and the proper ownership transitions at moves and returns. `validModule` requires distinct identifiers, a derivation for every body and a nullary entry point returning unit.

```coq
Theorem module_exact fs : checkModule fs = true <-> validModule fs.
```

The judgment shares representation choices such as literal recognition, slot lookup, resolved types and certified primitive signatures. It does not call the inference algorithm. A surface feature already lost during resolution is absent from both sides.

#### Execution agreement

[Direct.v](../proofs/Direct.v) interprets expressions and statements by keeping the unevaluated syntax on a continuation stack. It looks up a function by name and suspends its caller with the current locals, operands and remaining work. The compiler in [Language.v](../proofs/Language.v) instead emits blocks and resolves calls to addresses.

```coq
Theorem direct_correct M id w ds :
  image M (direct M id w ds) = timed M id w ds.
```

[Correspondence.v](../proofs/Correspondence.v) maps a syntax continuation to its residual code. The proof first commutes expression and statement decomposition with compilation, then proves equality for one timed step and inducts over the schedule. This applies to every resolved module, initial world and finite list of delays. Each prefix distinguishes continuing execution, a returned item, a specific fault and an undefined step. The world includes output bytes, raw output events, the remaining entropy stream, counters, allocation frontier and clock. Taking every prefix covers an ongoing computation without assuming termination.

Both semantics use the same primitive transitions in [Actions.v](../proofs/Actions.v). Agreement tests the order of these transitions, calls and resumptions. An incorrect primitive can be shared by both evaluators.

`checker_agreement` connects the results. At a fixed depth, acceptance is equivalent to the existence of a recognized and resolved module satisfying `validModule`, the prefix and budget checks, and execution agreement with the safety guarantees for `main`. The reverse implication uses the explicit static premises. Equal execution alone cannot imply typability. The audit derives this result from the bytes of each of the three accepted specification programs and the optional input file.

#### Component laws and limits

| Area | Machine-checked result | Boundary |
| --- | --- | --- |
| Integer bounds | [BoundLaws.v](../proofs/BoundLaws.v) proves enclosure under addition, subtraction and multiplication. `subset_exact` and `evidence_exact` distinguish inclusion, disjointness and partial overlap on well-formed intervals. | The arithmetic theorem assumes the operands lie in the supplied hulls. The evidence classifier operates on intervals. The Boolean file API discards the evidence carried by the diagnostic API. |
| Guards and constraints | [ValueLaws.v](../proofs/ValueLaws.v) characterizes both outcomes and operand orders for the six integer comparisons. It also characterizes successful validation with at most one repair and successful component checks. | A descriptor and its predicate are inputs. The proof does not derive arbitrary predicates from prose. |
| Iteration | [RankLaws.v](../proofs/RankLaws.v) equates indexed lookup to list enumeration and proves that a binary segment expands to the ordered ranks with no omissions. | This specifies expansion. An early return can stop before all ranks execute. |
| Draws | [DrawLaws.v](../proofs/DrawLaws.v) connects `drawOf` to its ticket sequence for every input word. Complete blocks repeat that sequence exactly. A word accepted by the rejection sampler gives the same machine value. | The machine expects preselected words. A raw bounded generator can introduce modulo bias. The proof assumes no probability law for an arbitrary entropy stream. |
| Selection | [PathLaws.v](../proofs/PathLaws.v) proves equality of the pending read lists for nested selections and the original full path. Each distinct affected counter is charged once on success. | Source elaboration must choose the correct receiver and path. |
| Definite denial | [StaticReads.v](../proofs/StaticReads.v) proves that rejection by the additional check yields a finite execution reaching `PermissionDenied` from a fresh world. | The analysis follows deterministic instructions and known branches from entry. It stops at calls, deferred loops, guarded dispatch and random choices. |
| Output | [Formatting.v](../proofs/Formatting.v) proves integer round trips, exact byte append and suppression on an expired argument. [DecimalLaws.v](../proofs/DecimalLaws.v) verifies the binary64 coefficient search. | Relating decimal grids to the significant digits of the rendered text remains open. |

[Conformance.v](../proofs/Conformance.v) checks observable output bytes, including LF, UTF-8, field names, special floats and exact fractions. A direct aggregate candidate of `in` uses payload types before recursive validation. With hour 23, `[h+1] in array<Hour>` is false while `[Hour(24)] in array<Hour>` is true. Record expressions run in source order. The completed layout and printed fields use ASCII name order. These are regression cases.

#### Binary64 decimal selection

For any valid finite nonzero value, `decimal_selection` proves that the actual 18-step search succeeds. Among all positive integer coefficients and integer exponents that round back to the same magnitude in the model, it chooses the largest exponent. At that exponent it minimizes absolute distance and breaks ties by an even coefficient. The proof handles negative inputs through their magnitudes. The sign, exceptional strings and final punctuation belong to the renderer.

The key steps are as follows.

1. `cell_closed` and `candidate_complete` justify testing only the two neighbours of the exact magnitude on each decimal grid. The interval need not be symmetric.
2. `grid_gap` bounds the distance to any other binary grid point, including across a change of exponent. `eighteen_grids` uses that bound to guarantee a successful decimal coefficient.
3. `decimal_places` bounds a positive integer by the number of digits in its actual decimal rendering. `starting_bound` and `grid_ceiling` prove that the initial exponent both permits the 18-step bound and skips no coarser solution.
4. `candidate_best` and `candidate_even_tie` establish the two tie-breaking conditions. The theorem identifies the string returned by `magnitudeText` with `displayGrid` on the selected pair. A separate textual specification would have to characterize the printed digits and decimal point.

#### Diagnostic results

Use `Modules.checkFileDetailed` to retain the procedures on success or the structured diagnostic on failure. `Modules.checkFile` still returns a Boolean. [Verdicts.v](../proofs/Verdicts.v) propagates failures through expression and statement checking. [Diagnostics.v](../proofs/Diagnostics.v) provides `explain` for the structured issue, `why` for its reason and `message` for English text. The renderer never executes the program.

```coq
From Coq Require Import String.
Require Import Diagnostics.
Open Scope string_scope.
Eval vm_compute in message
  "fn display(x:int[1..100]){let small:int[0..50]=x;}fn main(){}".
```

```text
fn display / statement 1 / binding small  Cannot prove constraint  allowed [0..50]  inferred [1..100]  outside [51..100]
```

For a strict `Digit` destination declared as `int[0..9]`, the following checks give different results.

| Initializer | Result | Reason |
| --- | --- | --- |
| `?int[0..9]` | Accepted | Every possible value is allowed. |
| `10` | Constraint violation | No possible value is allowed. |
| `?int[0..10]` | Cannot prove constraint | The inferred range includes both valid values and 10. |

[WriteLaws.v](../proofs/WriteLaws.v) proves this classification for compatible, strict, plain integer destinations and either a known integer or well-formed inferred spans. The proof uses inclusion and intersection on mathematical integers. `difference_report` characterizes each element in the reported difference. Inferred spans may overapproximate the reachable values.

[TicketLaws.v](../proofs/TicketLaws.v) handles compatible strict ordinary destinations with an additional predicate. For concrete values, a false answer and an evaluation failure have separate reasons. For an anonymous direct lottery with a nonempty ticket list, the checker accepts if every ticket passes, reports a violation if every ticket returns false and otherwise reports missing proof. `draws_exact` transfers the universal ticket test to all generator inputs when the generator realizes that list. This analysis uses the existing tickets and leaves symbolic integer intervals unexpanded.

[ArgumentLaws.v](../proofs/ArgumentLaws.v) specifies argument processing in parameter order, including missing and extra arguments. For a failing contextual array, `array_first_failure` exhibits a prefix of successful writes followed by the exact failed candidate. The element index is the starting offset plus the length of that prefix.

[DiagnosticTests.v](../proofs/DiagnosticTests.v) checks assignments, arguments, returns, nested arrays and records, loops, `odds`, policies, finite draws and skipped constant errors. `verdict_loses_evidence` proves that a consumer given only the Boolean cannot reconstruct the reasons.

The lower-level diagnostic uses function names, one-based statement numbers, field names, zero-based ranks and element indices where available. [Checking.v](../proofs/Checking.v) adds half-open UTF-8 byte spans and compares candidate diagnostics. `render03` prints the stable code and the structural description. Some declaration, operation, control-flow and permission failures still have group-level reasons. The scanner and recognizer distinguish token failure from failure to parse at the selected depth. The latter can indicate invalid syntax or insufficient depth.

For files containing an attribute marker `@`, the checker conservatively suppresses expected, inferred and outside intervals throughout the file, including unrelated bindings. It retains the expected name when available. [ReportBridge.v](../proofs/ReportBridge.v) proves `inspected_redaction` and `blocked_opaque`. With a declared zero read limit on the binding and all other descriptor and narrowing information fixed, changing the stored constant cannot change the variable expression produced by `Values.variable`.

For instance, `print(1/(x-1729))` used to report a constant zero divisor for one initializer of an unreadable `x` and a permission error for another. Both now give the permission error. The conservative treatment also loses some constant evidence. Passing `base(x)` from a zero-read integer into a strict digit destination now reports missing evidence for both 1 and 1729. For a binding with a read limit, `read_fact_erasure` proves that the post-statement environment drops the cached value and hint when the statement charges a positive read cost. The `exhausted_initializer` regression checks the same denial after an earlier read of either 5 or 6. This conservative rule can lose a fact even if another read is possible. Shared identities, nested limits and multiple reads within one expression still require a general noninterference proof.

#### From tokens to functions

| Step | Implementation and evidence |
| --- | --- |
| Resolve declarations | [SourceTypes.v](../proofs/SourceTypes.v) and [Declarations.v](../proofs/Declarations.v) register names, resolve forward type references in passes and check all function signatures before their bodies. A pass with unresolved names and no progress rejects the module. Recursive calls are allowed. |
| Check types and operations | [Schema.v](../proofs/Schema.v), [Values.v](../proofs/Values.v) and [Rules.v](../proofs/Rules.v) cover arbitrary and fixed-width integers, binary64, exact ratios, characters, strings, booleans, aggregates, enums and integer families. They implement range and condition tests, sets, membership, conversions, arithmetic and destination checks. Each additional primitive carries a proof of its signature against the erased evaluator. |
| Construct expressions | [Expressions.v](../proofs/Expressions.v) resolves names, operator precedence, calls, selectors and guards. [Aggregates.v](../proofs/Aggregates.v) builds values, checks contextual component writes and supplies enumeration, draws and metadata. [Inline.v](../proofs/Inline.v) checks acyclic deterministic helpers with local `let`, branches, early returns and finite loops. Arguments are evaluated once in source order. An unused argument can still fail. |
| Calculate probabilities | [Models.v](../proofs/Models.v) branches on explicit draws, reuses bound outcomes and threads path-local read budgets. `certified_mass` proves that a successful calculation has total mass one and returns the sum of the recorded true-event masses. [OddsLaws.v](../proofs/OddsLaws.v) proves both directions against a finite probability tree. Every parent path must have a child distribution. The rules multiply exact rational masses, preserve repeated bindings, thread credits and skip unselected operands. The reduction of primitive operators, ticket construction and capture of outer values remain shared. |
| Check functions | [ModuleCheck.v](../proofs/ModuleCheck.v) proves `infer_sound` by mutual induction over expressions and arguments. `flow_sound` checks both branches, live and unavailable slots, transfers, invalidation, returns and loop back edges. `module_sound` combines function proofs with the entry-point and linking conditions. Recursive calls need no bound on dynamic call depth. |
| Track permissions | [Permissions.v](../proofs/Permissions.v) checks the calculated read and write costs of local activations. [Contracts.v](../proofs/Contracts.v) accounts for reads inherited from parameters in direct return expressions. The machine independently checks the active counters and deadlines. |

#### Invalidation, transitions and sets

For a possible `die` assignment the machine evaluates the candidate once. `CheckDeath` inspects the top operand without another user read. The true path drops it and invalidates the existing destination. The other path validates and writes it. `ConditionalWrite` requires that both successor states satisfy the continuation's precondition. The source checker conservatively disallows reuse when the binding could be dead. The regression tests check both binding states and the remaining write credit.

An intermediate family computation uses `Unrouted`. The proof of `origin_result` preserves the starting tag when the integer operand occurs on either side. Arithmetic does not activate a new member until `RoutePending`. For example, with an initial value of 5 and an upper clamp of 19, the chain `x + 30 - 29` finishes at 6. Observing `x + 30` alone routes it to the clamped value. `base(x + 30)` exposes 35.

`set_outer_limits` proves that ordinary set operators introduce no outer limits from either operand. A declaration can add its own limits. Existing values can still carry active counters. `stable_scalar` checks the equality of the two zero membership results for a scalar float operand. Finite records use ASCII field name order for enumeration and payload layout.

#### Large ranges and loops

[Spans.v](../proofs/Spans.v) represents ordinary closed integer intervals by binary endpoints. There is no fixed maximum cardinality or loop count. `cardinality_exact` relates the sum of interval widths to enumeration length, `enumeration_exact` relates enumeration to membership, and `select_ok` proves membership of every in-bounds rank. `sample_ok` proves membership for every seed. Uniformity depends on the distribution of the input tickets. [SpanLaws.v](../proofs/SpanLaws.v) proves the membership equivalences for union, intersection and difference. The union result assumes each input interval has ordered endpoints. The empty list represents the empty set.

Empty loops retain structural and closed checks without emitting body effects. For positive counts the checker can emit individual iterations or use a reusable body. Only a reusable body needs the invariant at its back edge. `segment_safe` proves by induction on a positive binary count that splitting a sequence of ranks preserves that invariant. `series_safe` covers zero iterations too. [Language.v](../proofs/Language.v) and [Calls.v](../proofs/Calls.v) defer construction of the next segment until it is reached. An early return skips the remainder. For the separate pure helper evaluator, [IterationLaws.v](../proofs/IterationLaws.v) equates binary traversal with the linear list of ranks. It proves that evaluation stops at the first return or failure and falls through exactly when every iteration does. `LeaveScope` releases local registers between iterations. [Actions.v](../proofs/Actions.v) removes duplicate permission rows and activation records on storage. The proofs cover row and request membership, deadlines and the identities charged by a path read.

[ExtendedTests.v](../proofs/ExtendedTests.v) verifies an actual 129-iteration sum of 8,385, the cardinality of `u64`, and the first 15 outputs of a loop over a domain of size 10²⁰. It also tests rational and floating-point arithmetic, weighted odds, short-circuiting, moves, `die`, `typeof`, family transitions and narrowing. [Regression.v](../proofs/Regression.v) exercises additional positive and negative cases.

#### Scope and resource use

The practical cost of checking a contiguous interval depends on the endpoint representations. A stepped span, filtered set, composite domain, counted draw or exact probability calculation may still build a list proportional to the number of points, tickets or paths. A finite calculation can exhaust memory or stack space. There is no truncation to a preset number of values. The syntax depth is a separate parameter. The file interface and execution examples use `64 × (1 + bytes)` for EBNF combinator depth. This input-dependent heuristic is independent of the sizes of values in the file. Exhausting recognition depth prevents certification.

[Coverage.v](../proofs/Coverage.v) records the productions visited by complete parses of the accepted corpus. The audit generates its expected list directly from the two EBNF blocks and checks all 49 names. `trace_sound` connects trace endpoints to grammar derivations. `corpus_safe` proves safety of every file in the corpus. A production can have many alternatives, and a grammar trace cannot establish semantic conformance.

Some combinations still exceed the resolver's analysis. Examples include unrestricted aggregate path transfers, checking signed-zero invariance in arbitrary nested predicates, calls used solely for their effects in restricted helpers, and proving equal origins across distinct family bindings. The family router handles ordinary integer interval members with supported branch actions. Fixed-width and nominal identities are tracked during resolution. The compiled type invariant checks the structural and finite domains represented by the resolved types. It does not prove that resolution retained every source refinement or produced exactly the diagnostics required by the specification.

#### The attack program

[Attack.v](../proofs/Attack.v) computes acceptance of the complete source, including `Damage \ (Critical | Miss)`, the call to `attack` and the five-turn loop. `attack_safe` applies the module theorem with no typing premises. `attack_file_safe` checks the public entry point. The audit's `draft_attack_safe` transfers this result to the bytes extracted directly from the specification. Three reductions check the actual output events.

| Damage rolls | HP after each turn |
| --- | --- |
| 5, 5, 5, 5, 5 | 100, 100, 100, 100, 100 |
| 5, 6, 17, 18, 20 | 100, 94, 77, 41, 1 |
| 20, 20, 20, 20, 20 | 60, 20, 0, 0, 0 |

[ModuleTests.v](../proofs/ModuleTests.v) includes executable cases for mutual recursion, operand order, shadowing, early returns and skipped effects. Each negative case requires grammar recognition before checking rejection.

### From UTF-8 to mixed scalar bindings

[Scanning.v](../proofs/Scanning.v) reads the terminal alphabet of both EBNF blocks. It keeps identifiers and data separate from their grammar labels. It tracks open array types for the closing delimiter rule, tests adjacency for durations and counted draws, and recognizes a pattern before scanning comments in a pattern position. [Escapes.v](../proofs/Escapes.v) decodes quotes, Unicode escapes, character classes, escaped delimiters and counted repetitions. The input to `source_match` is a delimited pattern and a text string, both encoded in UTF-8. The result characterizes successful matching by the language of the parsed expression.

`recognized_file` recovers the decoded scalar stream, the result of scanning, an EBNF derivation and the domain of each accepted literal. `depth_sufficient` starts with a successful scan and a grammar derivation. It proves existence of a sufficient search depth. Neither theorem establishes that these lexical and contextual choices agree with all of the prose rules.

[Bindings.v](../proofs/Bindings.v) consumes that scanner's output. One accepted program is

```text
type Code is string[pattern: /^[A-Z]{3}-[0-9]{4}$/];
type Hour is int[0..23];
fn main() {
    let code: Code = "ABC-0512";
    let mut hour: Hour = 9;
    let rate: float = 0.5;
    let active: bool = true;
    hour = 10;
    print(code, hour, rate, active);
}
```

A file may declare closed integer intervals with signed endpoints and string types with a pattern or a scalar count (`len: n` or `len: a..b`). The checker supports the default strict integer policy, explicit `strict`, `wrap`, `clamp` and `bounce`. A single parameterless `main` follows the declarations. It contains straight-line code with an optional final bare return. Each `let` or `let mut` binding requires an explicit type and a literal initializer. Primitive choices are integer, float, boolean, character and string. Plain assignments take literals. Mutable integer bindings also accept `+=` and `-=` with signed integer literals. Output arguments are local names. General expressions, variable-to-variable assignments, nested scopes and calls to user functions are outside this checker.

#### Soundness of the executable checker

```coq
Theorem typecheck_sound depth source :
  typeCheck depth source = true -> fileSafe depth source.
```

The premise is a computation on the input bytes. The conclusion supplies the loaded function, its typing derivation and a safety property for every initial world and every finite delay schedule. Execution maintains the machine invariant, never reaches `Stuck` and returns the internal unit value on normal exit. The shared state satisfies `extends`. The stronger evidence in `checked_source` also includes a grammar derivation for the same token stream.

1. `slots` collects local declarations. The predicate `ready` requires each initialized register to contain a value in its declared domain and each other register to be vacant. `reads_typed` checks availability of every output argument.
2. `checkedLiteral` applies an integer policy at a destination and rechecks its domain. `length_exact` relates the length test to the number of decoded Unicode scalars. For example, `ハ` counts once while `e\u{301}` counts twice.
3. The checker tracks exact integer values through this fragment. It folds strict updates only after proving membership by computation. For correcting policies it emits a read, arithmetic and one destination check. `offset_agrees` proves that evaluating the emitted candidate under the recorded facts yields the predicted value. `offset_typed` proves the result type and absence of transfers independently of the accuracy of those facts.
4. `store_sound` requires a vacant slot for initialization and a mutable occupied slot for reassignment. `ready_after` restores the invariant after each write. Induction over the command list gives `body_checked`. The `constructed` theorem then derives a well-formed module and `timed_safety` supplies execution safety.

#### The Hour and Name example

[SpecProgram.v](../proofs/SpecProgram.v) computes acceptance with `vm_compute` and proves `first_safe` by applying the general theorem. The input contains both the named string and the wrapping counter. No resolved syntax tree or typing derivation is supplied by hand. The stronger program-specific theorem `first_terminates` covers arbitrary starting worlds and all schedules of 18 machine steps. The execution has finished by then and has appended exactly one line containing the scalar string `Saku` and integer zero. These are values before text formatting. The step count describes this machine and program only.

The negative examples first require a successful grammar check. A scanning failure cannot make a test for a strict overflow, an immutable write or an invalid string length pass.

### Interval programs and declaration fragments

[Lexing.v](../proofs/Lexing.v) starts with a Coq byte string and validates UTF-8. It scans ASCII identifiers, decimal integers, punctuation, policy and result arrows, adjacent counts, whitespace, line comments and non-nested block comments for the supported fragments. The index of a word's first occurrence identifies the word. `different_interned_names` proves that two words present in the stream cannot share an index unless they are equal. A comment can separate two tokens but cannot join two pieces of an operator. This smaller scanner is specific to the earlier token representation. The mixed scalar checker above uses the wider scanner.

[SourceFiles.v](../proofs/SourceFiles.v) runs two checks on the same lexical stream. The generic recognizer consumes all the terminal labels, and a specialized parser consumes the tokens with their identifiers and numbers. `read_sound` recovers a valid decoded scalar sequence and an EBNF derivation. The executable examples include this complete input.

```text
type Hour is int[0..23] => wrap @writes(3);
fn main() {
  let mut h: Hour = 23;
  /* cross the boundary */ h += 1;
}
```

For every successful `build depth source = Some p`, `file_safety` gives that grammar witness, a typing derivation for the instrumented module, and the machine invariant for every initial world and delay schedule. If the run finishes, its exposed cell belongs to the declared interval. The clock file reduces to 0 with two remaining credits. The instrumented exit transfers the cell to the verifier. It does not add a value-returning entry point to the surface language.

`function_file_safe` instead connects the conditional declaration fragment to the single-parameter scalar machine in §4. `family_file_safe` checks a bundle of member declarations and proves tag uniqueness after successful updates. The latter two inputs are declaration fragments. Combining their syntax with a `main` function is outside these entry points. Search depth is an input to the recognizer. The specialized checks return `None` for unsupported inputs, syntax failures or insufficient depth, so this interface is not a diagnostic implementation.

### Integer programs and write limits

```text
type Hour is int[0..23] => wrap @writes(3);

fn main() {
    let mut h: Hour = 23;
    h += 1;
    return;
}
```

`parseProgram` reads one named closed integer interval and a parameterless entry point with one mutable binding. Bounds, initializers and reset constants may be signed. The short policies are strict (also the default), clamp, wrap, bounce and respawn. An optional `@writes(n)` follows the policy. Each edit uses `=`, `+=` or `-=` and an unsigned integer literal. `edit_exact` characterizes every accepted edit and its unconsumed suffix in both directions. A loop over the declared interval expands one literal edit per element. The loop binder must be unused and distinct from the mutable name. A final bare return is optional.

`compileTokens` checks the interval, reset value, lowered assignments and quota. The first instruction initializes the cell from a literal. The total memory model uses the lower endpoint as padding before initialization. No source expression can read the padding. `prepared` derives all three premises of the integer checker from acceptance. By §1 and §3, every instruction prefix preserves the interval, the whole program produces an in-range value, and no reachable source state has a failed adjustment.

For an explicit quota, `metered` checks one private write identity per replacement. `metered_agrees` proves that, given enough credits, metered execution returns the same memory as the ordinary interpreter. `quota_prefix` discharges that bound for every prefix of the checked edits. After initialization and $k$ replacements, the remaining allowance is $n-k$ and every unrelated balance is unchanged. The example stores 0 with two credits left. This argument is specific to one cell with no shared identities.

### Conditional functions, draws and exact probability

`parseFunction` accepts a declaration with one boolean parameter, an integer result and an `if` chain ending in `else`. Each arm returns one literal or reference. Parenthesized guards and the closing semicolon on each return are mandatory. Lowering constructs nested `IfThen` terms. For a checked call, `function_tokens_safe` derives absence of a stuck state from §4. Any successful result is an integer, time cannot decrease and no balance increases. The depth cutoff remains possible.

`parseDraw` covers a named or integer atom with an optional singleton constraint, including counted draws and a single selector after grouping. `ungrouped_refines` and `grouped_selects` distinguish `?T[0]` from `(?T)[0]`. `no_index_fallback` rejects a second ungrouped bracket. These are syntax results. The parser does not decide whether the type is enumerable or the selector is valid for the result.

```text
let p: rational = odds { let n: int[1..2] = ?int[1..2]; n == 1 };
```

`oddsBinding` requires the reference to match the local binder, a nonempty closed interval with unsigned endpoints, and an unsigned comparison literal. Both bindings end in `;` and the final comparison has no terminator. `binding_counts` compares the weighted decision tree with an independent enumeration of all integers from the lower to the upper endpoint. The numerator counts occurrences of the tested value and the denominator counts all outcomes. The example reduces to the canonical rational $1/2$.

### Explicit transition families

`loadFamily` reads a bundle of ordinary closed `int` intervals and one final `family` declaration. The member actions in this subset are strict, clamp and `evolve`. The parser checks branch terminators, the declaration terminator and duplicate directions. `install_sound` relates the selected rows to the names in the declaration, in list order. `ordinary_untagged` proves that interpreting the same member list as an ordinary union in a supplied registry yields only an integer on success and cannot install a router.

The checker requires at least two distinct members, nonempty disjoint intervals, valid non-self targets and connectivity when edge directions are ignored. `visit_sound` constructs an undirected path from the first member to each visited row. `loaded_connected` lifts this to every listed member. `forward_stays_inside` checks directed forwarding separately. `checked_disjoint` derives unique membership from the pairwise interval test.

`activation_iff` proves that an untagged candidate succeeds exactly when it belongs to the union and passes the supplied final predicate. For a pending update, `advance` starts with a supplied member identifier and spends at most one visit per listed member before the bound runs out. The router carries the original integer through forward edges. `activation_unique` and `transition_unique` prove that every successful result from a loaded family has exactly one accepting tag and passes the predicate. The examples distinguish fresh construction of 1000, which fails, from a pending update starting at `Egg`, which reaches `Phoenix(999)`. Deriving the origin, compiling predicates and allocating family lifetime identities remain separate obligations.

## Why the invariant distinguishes pending results

```text
type Hour is int[0..23] => wrap;
let mut h: Hour = 23;
h += 1;
```

At the addition the mathematical value is 24. The carried name is still `Hour`. The write normalizes the value to 0. The assertion that every intermediate integer belongs to the domain of its carried name is therefore false. The proof keeps the name, the possible results of an expression and the allowed stored values separate. See [finalization contexts](language-specification.md#when-a-value-becomes-final).

`Intervals.clock_typed` proves the typing derivation. `Intervals.pending_24` computes the intermediate result. `Intervals.clock_runs` evaluates both writes and proves that address zero contains 0 at termination.

## 1. A direct theorem for integer assignments

### Syntax and static judgment

`Source` works after identifier resolution. The initial environment contains initialized integer bindings. The fragment supports integer constants, variables, unary negation, addition, subtraction, `base`, and finite sequences of assignments. An update such as `h += 1;` in this fragment is represented by `h = h + 1;`. There are no effectful right-hand sides or lifetime annotations here.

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

The control graph in [Kakoi.v](../proofs/Kakoi.v) has explicit storage and permission operations. Its typing rules are inductive propositions. Section 3 relates the integer checker to this graph. The stack compiler in section 4 has a different target.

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

`Families.resolve` is a separate bounded routing function. Each forward edge keeps the original candidate and consumes one unit of traversal fuel. A repeated visit or an exhausted bound fails. Every successful exit passes both membership tests in `Families.commit`. Induction on the fuel proves `route_safe`. Pairwise disjointness then proves `unique_tag`. The lemma proves safety for any fuel. The [family checker](#explicit-transition-families) derives disjointness and graph properties for the interval subset. The general routing lemma alone proves neither completeness of the fuel bound nor activation of member lifetimes.

## 3. From the integer checker to the control graph

`transfer` quantifies over a source step relation, a predicate for erroneous source states and a relation $R$ between source and machine configurations. For an accepted source program there are three obligations.

1. **Initialization.** Produce a linked machine program and a well-formed initial configuration $q_0$ with $R(s_0,q_0)$.
2. **Simulation.** If $R(s,q)$ and $s\to_S s'$, exhibit a finite machine execution $q\to^*q'$ with $R(s',q')$.
3. **Error reflection.** If $R(s,q)$ and $s$ has a source type error, exhibit a time at which $q$ steps to `stuck`. Specified failures must be distinguished from type errors.

*Proof of the conditional result.* Induct on source reachability and compose the simulated finite executions. Error reflection at the final related state would contradict `type_safety`. Thus no reachable source state satisfies the error predicate whenever the three premises hold. ∎

[Bridge.v](../proofs/Bridge.v) discharges all three obligations for §1. Its relation requires the machine store to hold exactly the mathematical integers in the source memory and the remaining commands to equal the lowering of the remaining assignments. The initial state uses an all-live status map. Expression induction proves `eval_agrees`, including negation lowered to subtraction from zero. The interval and policy cases prove `lower_finish`. A successful source step now takes one machine step (`simulate`), while a failed adjustment produces `stuck` at the same write (`reflect_error`). The `transfer` theorem therefore gives

$$
\mathrm{organized}(g)\land\mathcal I_g(m)\land\mathrm{check}(g,p)
\land (m,p)\to_S^* t \quad\Longrightarrow\quad \neg\mathrm{bad}(g,t).
$$

These premises contain no oracle for the behavior of the program. In particular, `code_typed` constructs the command derivation from the boolean check.

## 4. Named functions and compiled expressions

### What the checker proves

[Frontend.v](../proofs/Frontend.v) takes interned names, a finite list of single-parameter definitions $D$ and a closed entry expression $e$. Its six scalar kinds denote integers, booleans, rationals, floating-point data, scalar strings and characters. Its syntax also includes conditional expressions, explicit integer-to-rational conversion, string indexing, parsed patterns, weighted integer draws and prebuilt probability trees. The checker registers all functions before checking bodies. It rejects duplicate function names and attempts to call a parameter that shadows a function. It checks both arms of a conditional and requires the same kind and availability after each. It evaluates deterministic closed subexpressions independently to catch errors even in skipped branches.

Let $s_0$ have empty local storage, bank $b$, clock $t$ and a stream of draw indices. Let $C_d$ run compiled code with call depth $d$ and $E_d$ run the direct evaluator. For arbitrary $b,t$, draw stream and $d$, `checked_execution` proves

$$
\begin{aligned}
\mathrm{accept}(D,e)=\mathrm{Some}(k) \;\Longrightarrow\;&
 C_d=E_d \land C_d\ne\mathrm{Some}(\mathrm{stuck}) \\
&{}\land\ \forall p,s.\ C_d=\mathrm{Some}(\mathrm{ok}(p,s)) \\
&\qquad\Longrightarrow
 \mathrm{raw}(p)\in\llbracket k\rrbracket \land t\le\mathrm{now}(s)
 \land \forall i.\ \mathrm{budget}(s,i)\le b(i).
\end{aligned}
$$

The outer `None` means that the calculation requires greater call depth. `Some (fail f)` reports a checked failure. The six failure constructors are division by zero, bad index, predicate failure, correction failure, permission denial and deadline expiry. `Some stuck` represents an undefined reduction, including a wrong operand kind, a missing slot, a strict mismatch or a stack underflow. The proof excludes this last outcome. It does not show that all well-typed programs terminate or avoid checked failures.

### Proof structure

1. **Elaboration.** `infer_sound` inducts on the named syntax. A parameter reference must agree with the binder and be available. A transfer removes availability. A call looks up the formal kind and checks the actual argument against it. At a branch, both derivations start from the guard's output context. `link_checked` lifts these results to the entire definition list. The implementation fills unused indices with a total default. `resolve_correct` proves that a successful lookup refers to a real declaration. An unresolved call cannot pass inference.
2. **Preservation through effects.** Write $K\models s$ when each accessible slot contains a packet with a payload belonging to its assigned semantic domain. The judgment $K\vdash_a e:A\Rightarrow J$ describes a successful expression in observation or transfer mode. By structural induction, `term_safety` preserves $J\models s'$ and returns a payload in $A$, allowing checked failures and depth cutoffs. The binary case first uses the left output context for the right operand, then `pair_safe`. Neither the direct evaluator nor the machine consults the typing derivation.
3. **Calls.** `recursion_safe` inducts on depth, simultaneously for all functions. At zero a call suspends. At successor depth a fresh parameter cell contains the transferred value. The body runs using the induction hypothesis, then the return checks liveness and restores the caller's slots. Time, the counter bank and unused draw indices come from the callee. `compiled_effects` proves that successful execution cannot reverse the clock or replenish a counter.
4. **Compilation.** `compile_continuation` quantifies over an arbitrary stack, continuation and call interpretation. Executing the compiled prefix equals evaluating the expression and then continuing with its result pushed on that stack. The induction uses associativity of sequencing and splits on the guard. `calls_agree` proves by induction on depth that compiled bodies implement the direct calls. Hence `compiler_correct` holds even on untyped trees. The evaluators share primitive operations, so this theorem does not establish the fidelity of those primitives to external specifications.
5. **Depth independence.** `stable` proves that a completed answer at depth $d$ remains identical at every $d'\ge d$. For two completed answers, compare the depths and apply stability to the smaller one. This gives `unique_outcome`. Define unbounded evaluation by the existence of a completed finite-depth run. `unbounded_safety` then excludes `stuck` for every such outcome. Divergence has no completed outcome.

### Statements and argument lists

[Statements.v](../proofs/Statements.v) runs compiled expressions inside a resolved statement interpreter. `prepare_safe` threads the post-context of each argument to the next and constructs a pointwise typing proof for the resulting packets. `parameters_valid` installs them in fresh numbered slots and resets read receipts. `Enter` is an inline tail call with any number of arguments. The recursive function table in `Programs.v` still uses one parameter.

A line event records the argument values before text formatting. `PrintLine` prepares all arguments in order and checks every deadline at the final clock reading (`all_live`). A failed line emits nothing. Prefixing a successful line to the later trace preserves it even if a later statement fails. `loop_checked` handles a finite, supplied enumeration by induction over a continuation that the body may discard on an early return. `statements_safe` excludes stuck execution and proves the return type for a typed block. Constructing that derivation from an arbitrary source block remains outside the checker.

## 5. Domain and effect proofs

### Numeric values, constraints and strings

`ratio_canonical` derives positive denominator and coprime numerator and denominator from the canonical rational representation. Arithmetic uses `Qc` operations. The float domain requires `valid_binary 53 1024` on every payload, including intermediate arithmetic results. The named checker also rejects nonfinite decoded literals. In [Binary64.v](../proofs/Binary64.v), one integer unit represents $2^{-1074}$. A nonnegative finite magnitude is $2^s m$ units for $0\le s\le 2045$ and $0\le m<2^{53}$. If $s>0$, then $m\ge 2^{52}$. Zero is encoded separately. `encoding_iff` relates this grid for positive mantissas to the standard library's validity test.

For an exact magnitude $n/d$ in these units, `scale_bounds` places the quotient on a grid with spacing $2^s$. `global_nearest` compares the rounded result with every grid, including candidates with larger exponents and finer grids below a power of two. `round_spec` proves the tie rule on the selected grid and overflow when the rounded magnitude reaches $2^{2098}$ units. `decimal_conversion` connects that result to the coefficient and scale of a decimal literal. The conversion rejects overflow.

Addition combines signed units, multiplication divides the product of the units by $2^{1074}$, and division scales the numerator by $2^{1074}$. Each finite operation rounds once. Subtraction uses sign reversal followed by addition. Exceptional cases are explicit. The `pair_safe` and `unary_safe` proofs use closure lemmas for these operations. This establishes representation safety. The development has no independent equivalence proof against an external IEEE 754 semantics, including its special cases and comparisons.

`Pattern.full_match` proves full-string acceptance against an independently defined language semantics. The key derivative identity is $s\in L(\partial_c r)\iff c::s\in L(r)$. The star case permits a nullable repeated expression. String indexing preserves the scalar predicate by extracting a member from a list whose every element is a scalar. Input is already decoded. A strict finalization requires a proof that all values in the incoming domain pass. A repair must preserve the base shape on success, and the evaluator rechecks membership after repair.

### Sets and probability

Set membership returns an optional boolean. Failure propagates only from an evaluated operand. `filter_exact` proves duplicate freedom and the exact result of filtering a finite list with a supplied equality decision. `ticket_law` proves the number of tickets for an event equals the sum of weights of its favorable entries. `ticket_index` identifies each in-range position. This gives the weighted law for uniformly sampled ticket positions. Modular indexing of an arbitrary random word need not produce that distribution.

For a node with weights $u,v$ and child counts $(i,j),(k,l)$, `Chance.count` computes

$$
(u i l + v k j,\ (u+v)jl).
$$

`weights_exact` compares this recurrence to explicit replication of the lists of leaf results. `Chance.count_bounds` gives a positive denominator and a numerator between zero and the denominator. `odds_exact` gives the canonical rational probability. `Chance.exact_paths` rejects a tree containing any invalid path, including a path of arbitrarily small positive weight.

### Permissions and deadlines

A packet holds a payload, limits and read identities still owed by this occurrence. Stored values owe all their reads. Directly observing a temporary pays only its outstanding reads. `auto_move` clears a restricted source and preserves the bank. `auto_read` and `deliver_exact` prove one debit per distinct requested identity and no debit for other identities.

For a supplied layout of component paths, two paths overlap if one is a prefix of the other. `gather_exact` proves exact inclusion of identities from overlapping paths. `observation_exact` charges only outstanding occurrences there while checking deadlines across the entire aggregate. `Inspect` runs this algorithm on a supplied aggregate and a fixed chain of fields and offsets. In contrast, the generic binary `Index` works on already evaluated packets with flat limits.

`commit_atomic` either returns the unchanged pre-commit layout and bank or spends exactly the old write identities and installs the new layout. `retained_exact` matches surviving rows by exact path. `no_extension` retains the old aggregate deadline even when its earliest component disappears. `Evolve` applies the family router and attaches the supplied limits for the selected member. The model takes counter identities as inputs.

### Dynamic selection

[Selection.v](../proofs/Selection.v) takes a receiver value with a supplied layout. A selector is either a field name or a compiled integer expression. At each step, `walk` checks the receiver and previous deadlines, evaluates the current index in observation mode, combines the deadline with that of the index, then rechecks liveness before testing bounds. A field step or successful bounds check advances the path without charging its payload. The end of the path calls `observePath`.

`compiled_selection` follows by induction on the selector typing derivation using `closed_code` and `term_safety` for each index. `factor_walk` reconstructs a trace of index evaluations and a single final observation from any successful result. Applying `observation_exact` to that last step proves `dynamic_charge`. Its reference bank is the bank **after** evaluating the indices. When the index and path share an identity, they may therefore spend two credits. The examples cover both a one-credit denial and a two-credit success, plus expiry of an earlier index before a later bounds check.

## 6. Safety across function calls

### Statement of the theorem

In [Language.v](../proofs/Language.v), let $M$ be a finite list of functions, $f$ the function selected by a parameterless entry name, and $w$ the initial world. Each function has a list of parameter domains, a result domain, a local declaration table and a statement tree. Names of functions are resolved against the entire list. Locals already have addresses. A semantic type is a predicate on untyped data.

`wellFormed M` requires distinct function names, compatibility of the parameter types with their slots, and a `flow` derivation for every function with no reachable fall-through. The derivation tracks usable locals, the effects of argument evaluation, and the type of each expression. It contains no premise about the future execution of the compiled program. Let $a$ be the configuration reached by executing the compiled module for the finite sequence of delays $d$.

$$
\begin{aligned}
&\mathrm{wellFormed}(M) \land M[\mathrm{address}(M,main)] = f
   \land \mathrm{inputs}(f) = [] \\
&\quad\Longrightarrow
  \mathrm{invariant}(\mathrm{compile}(M),\mathrm{output}(f),a.pc) \\
&\qquad\land\ a.pc \ne \mathrm{Stuck} \\
&\qquad\land\ (\forall v,\ a.pc=\mathrm{Finished}(v)
  \Rightarrow \mathrm{output}(f)(\mathrm{content}(v))) \\
&\qquad\land\ \mathrm{extends}(w,a.shared).
\end{aligned}
$$

[`timed_safety`](../proofs/Scheduling.v) quantifies over every such sequence, without fixing a recursion depth. An empty sequence covers initialization. A finite prefix may end in a running configuration. An expired operand, a failed predicate, a denied charge or division by zero can end execution in a diagnostic. An operand of the wrong shape, an unbound load and a stack underflow would cause `Stuck`. The theorem excludes that state. It makes no general termination claim. The model can inspect a non-void test function directly. The executable entry point in the specification must return `void`.

### Why the result composes

1. **Expression order.** A mutual induction on `typed` and `typedArgs` proves that compilation preserves an arbitrary operand stack below the result. Arguments execute left to right. The last argument is on top and `bindArgs` puts them into parameter order. A return discards the remaining block. The continuation in the statement theorem handles a normal fall-through separately. The list-based `finite_loop` lemma covers explicit sequences. The module checker uses `series_safe` and deferred code for ranked iteration.
2. **Storage.** A flow context describes what may be used. Independently, `resident` requires every physically occupied register to contain a value in its declared domain. This also holds in suspended callers. `registers_preserved` uses a case analysis on register changes. The new payload on a write has the declared type even if the previous flow fact was weaker or the binding had been moved. `assignment_reserves` excludes a transfer of the target anywhere in its candidate, including inside an argument.
3. **Calls.** The `Waiting` rule stores the caller's registers, remaining operands and the continuation expecting the callee's result. A call consults the linked module and checks that all saved arguments are still live. A return checks its result's deadline and plugs it into the saved continuation. The callee and caller use the same world. No induction over a recursive call graph is necessary.
4. **Time and resources.** A world holds a clock, a monotone counter allocation frontier, balances, an input stream and an output trace. `extends` preserves the output prefix, permits time to advance and forbids any increase of a balance below the old frontier. The proof allocates counters above all previously allocated identities. `activation_preserves` proves that old balances survive allocation unchanged. `no_reactivation` prevents a matching declaration, path and restriction kind from issuing a new allowance. The interpreter computes path prefixes when it prepends an array element. Selection keeps ancestors and descendants and preserves the aggregate deadline.
5. **Failures.** `commitWith` checks the old payload, stages the new limits and returns a successor ledger only on success. `atomic_declaration_write` gives the exact debit per old identity. `deadline_stays_expired` and `expired_cannot_be_replaced` exclude revival by waiting. `first_failure` proves that a diagnostic freezes the world for every future schedule. In `expiry_at_output`, the first argument has already consumed a credit. The second argument finishes exactly at the deadline. No line is emitted and the credit stays spent.
6. **All prefixes.** `block_step` combines instruction preservation with the call-stack invariant. `clock_preserves` permits time to change between any two steps. Induction on the schedule and transitivity of `extends` give the stated result. A separate `source_safety` theorem covers the step-count interpreter.

### Reading operands and reserving a receiver

In [Language.v](../proofs/Language.v), `selection_reserves` rules out a transfer of the indexed register anywhere in its index expression. This includes a transfer to a nested call. The typing rule requires the receiver to be available before and after evaluating the index. The compiler emits a liveness check before evaluation, an observation of the index before the bounds check, and a separate path read. [Actions.v](../proofs/Actions.v) checks liveness again when using the index. This rule covers a single indexed register. The independent [selection model](../proofs/Selection.v) handles longer paths. Applying the single-index operation repeatedly would observe intermediate values and is not a derivation for a whole path.

The compiler also observes arithmetic and comparison operands before moving to the next operand. Received rows carry no outstanding charge for the same observation. The regression cases in [Integration.v](../proofs/Integration.v) show that an unreadable index fails before a bad position, an invalid position retains a completed read, and an unreadable left operand prevents activation of the right operand. These are execution tests of the resolved machine. A source checker must still reject statically known violations.

### Executable witnesses

[Attack.v](../proofs/Attack.v) loads and executes the source directly. [Showcase.v](../proofs/Showcase.v) retains the earlier, independently constructed tree with explicit finalization. The source proof does not depend on that tree.

[Integration.v](../proofs/Integration.v) checks a two-parameter recursive multiplication with an addition still pending in the caller. The invocation with 3 and 7 returns 21. The family test changes variants three times. Leaving the second variant uses its one read, and re-entry leaves the balance at zero. The interval bridge translates the clock program with `@writes(3)` into the common machine. The example checks the same final value as the interval interpreter and two remaining credits. `tokens_to_calls` proves the general in-range property. Equality of every run of these two interpreters would require a separate simulation.

### Supporting proofs

| File | Result | Input boundary |
| --- | --- | --- |
| [Literals.v](../proofs/Literals.v) | UTF-8 decoding produces scalar strings. Integer rounding minimizes absolute error and chooses even on a tie. Every accepted decimal encoding is finite and passes `valid_binary`. | Decimal coefficient, number of places and sign are supplied. The conversion uses the cross-grid rounding theorem in [Binary64.v](../proofs/Binary64.v). |
| [Patterns.v](../proofs/Patterns.v) | A parser handles grouping, alternatives, anchors, classes and quantifiers. Bounded repetition agrees with a decomposition into matching words. Accepted matches agree with the resulting regular language. | [Escapes.v](../proofs/Escapes.v) supplies the token stream from decoded text. |
| [Refinements.v](../proofs/Refinements.v) | A checked topological rank excludes dependency cycles. Lookup agrees at all sufficient depths. Additional results cover nested component identity, strict destinations, membership narrowing, product intervals and text checks. | Dependency lists for helpers, normalized structural keys and predicates must already be supplied. |
| [Comparisons.v](../proofs/Comparisons.v) | Recursive compatibility precedes payload inspection. A compatible comparison on conforming values produces an answer. Record lookup respects names. | Canonical field descriptors and non-NaN evidence for ordered floating-point components are inputs. |
| [Sampling.v](../proofs/Sampling.v) | For a nonempty ticket list, enumerating a uniform input word yields complete copies of the list followed by rejected words. Weighted boolean experiments preserve a reused binding and skip unselected branches. | Rejection sampling assumes a uniform input range and needs enough words. The abstract machine consumes supplied ticket indices. Its arbitrary input stream alone gives no probability guarantee. |

## 7. Scope of the result

### Independent rules and their correspondence proofs

The 16 `Draft*.v` modules import Coq libraries and other independent specifications. [check.sh](../proofs/check.sh) compiles them before any implementation module in a fresh directory. Each bridge imports both sides and states its input conditions. For instance, proving a fact about a supplied descriptor does not establish that a particular piece of source text produced that descriptor.

| Boundary | Independent rule | Connection to the implementation |
| --- | --- | --- |
| Bytes and comments | [DraftText.v](../proofs/DraftText.v) specifies a file as a concatenation of scalar encodings. A block ends at its first terminator. | [TextBridge.v](../proofs/TextBridge.v) proves `file_encoding`, `line_exact`, `block_exact`, maximal identifier parts and positional decimal accumulation. The scanner now advances one scalar after each failed terminator test, so `/*a*/` and `/*ab*/` both close. |
| Numeric literals | [DraftLexemes.v](../proofs/DraftLexemes.v) requires a digit immediately after the decimal point. | [LexemeBridge.v](../proofs/LexemeBridge.v) proves `numeral_exact` including the unconsumed suffix, integer payload or rounded finite binary64 value. The caller checks the leading digit. |
| Characters and strings | [DraftQuotes.v](../proofs/DraftQuotes.v) defines the short escapes and one to six hexadecimal digits for a Unicode escape. | [QuoteBridge.v](../proofs/QuoteBridge.v) proves `literal_body_exact` with scalar validation, the single-character requirement and the exact remaining input. The length-based search bound is sufficient. |
| Ordinary tokens | [DraftTokens.v](../proofs/DraftTokens.v) gives the operator inventory, longest match and array delimiter exception. | [TokenBridge.v](../proofs/TokenBridge.v) proves `one_exact` for every nonempty decoded input and supplied angle depth. Selecting the lexical context, including pattern mode, remains a separate step. |
| Strict writes | [DraftReports.v](../proofs/DraftReports.v) distinguishes containment, disjointness with a witness and partial overlap of mathematical sets. | [ReportBridge.v](../proofs/ReportBridge.v) proves `strict_decision_iff` for compatible strict destinations and well-formed inferred integer spans. It proves opacity of variable construction under a declared zero read limit and redaction of interval fields in restricted files. |
| Binary64 | [DraftNumbers.v](../proofs/DraftNumbers.v) defines the spacing, nearest-even condition, signed zero, overflow and exceptional cases. It uses Coq's `spec_float` as a data type. | [NumberBridge.v](../proofs/NumberBridge.v) proves uniqueness and equivalence for nonnegative rational magnitudes with positive denominator, arithmetic results, decimal conversion and ordering. Ordering assumes canonical inputs. These results concern the operations in Kakoi. |
| Domains | [DraftRanges.v](../proofs/DraftRanges.v) defines a union of arithmetic progressions clipped to the storage interval. | [RangeBridge.v](../proofs/RangeBridge.v) proves `all_clauses_exact` for arbitrary lists of positive-stride integer clauses with optional, open or closed endpoints over one base interval. An omitted upper bound now uses the final interval endpoint. For example, `u8[250..]` contains six values. Additional lemmas cover substring tests, products and conjunctions of supplied checks. |
| Patterns | [DraftPatterns.v](../proofs/DraftPatterns.v) counts a decomposition into matching pieces, including empty pieces. | [PatternBridge.v](../proofs/PatternBridge.v) proves `language_exact` for every legal tree and `pattern_exact` for its fully grouped, anchored token spelling. Other spellings and malformed source patterns still need a lexical and parsing equivalence proof. |
| Calls | [DraftControl.v](../proofs/DraftControl.v) relates argument order to the caller's suspended values and specifies return to a caller or completion. | [ControlBridge.v](../proofs/ControlBridge.v) proves `dispatch_exact` for a found function and `return_exact` for arbitrary frames. The rules include wrong stack shapes, arity mismatches and expiry. Function lookup and expression evaluation precede the entry relation. |
| Output | [DraftOutput.v](../proofs/DraftOutput.v) requires UTF-8, ordered arrays, a sorted permutation of record entries and one LF per line. | [OutputBridge.v](../proofs/OutputBridge.v) proves `encode_all`, `record_order` and compositional formatting rules for arrays, records and whole lines. The line rule assumes matching argument and descriptor counts. Some leaves, including decimal strings, are supplied as prepared text. |
| Ownership and time | [DraftEffects.v](../proofs/DraftEffects.v) defines read and write sets by path intersection, debit by counter identity, and deadlines by all applicable limits. | [EffectBridge.v](../proofs/EffectBridge.v) relates selection, moves, loans and occupied-cell replacement to those rules. It proves balance changes, deadline preservation, the read set after replacement and independence of access status from payloads for equal limit layouts. |
| Transitions | [DraftChoices.v](../proofs/DraftChoices.v) defines a finite derivation through distinct tags without a search bound. | [BandBridge.v](../proofs/BandBridge.v) proves `start_exact`, `transition_exact` and `failed_transition` for validated integer families and a supplied final predicate. The executable visit limit suffices for every successful derivation. |
| Sampling | [DraftChoices.v](../proofs/DraftChoices.v) defines complete ticket blocks and retries. [DraftLimits.v](../proofs/DraftLimits.v) defines convergence by integer inequalities. | [SamplingBridge.v](../proofs/SamplingBridge.v) characterizes the draw and suffix for arbitrary word lists. For independent uniform words, a nonempty ticket list and a word range covering the list, `retry_chance` gives the exact conditional ratio at every positive length. [LimitBridge.v](../proofs/LimitBridge.v) proves that the unconditional event frequency approaches the weight fraction. An arbitrary machine entropy stream has no such distribution assumption. |

### Why proof capabilities matter

The [Draft 0.2 rules](https://github.com/Saku0512/Kakoi/blob/dd6552f02764aacdfd7f21105b2d6982ecc6d67d/docs/language-specification.md#minimum-static-checks) allowed stronger sound evidence beyond interval arithmetic. [v0.3.0](language-specification.md#range-inference) specifies interval arithmetic for this decision. Consider this complete source file.

```text
fn cancel(x:int[0..9]){let z:int[0..0]=x-x;}fn main(){cancel(3);}
```

Subtraction of the two intervals yields `[-9..9]`. That interval intersects the target and contains values outside it. Tracking that both reads refer to the same immutable integer proves the exact result `{0}`. [DraftProfiles.v](../proofs/DraftProfiles.v) proves soundness of both analyses for this obligation. The theorem `no_common_verdict` proves that they give different decisions for every nonsingleton input interval.

[ProfileBridge.v](../proofs/ProfileBridge.v) computes the actual source diagnostic, including the binding, the target and the inferred interval. The checker reports `MissingEvidence`. The theorem `not_all_permitted_outcomes` refutes equality between this deterministic result and the union of the two permitted decisions on this example. This refutation concerns one obligation under Draft 0.2. v0.3.0 requires the interval decision here. The theorem `checker_profile` confirms that choice on this example. It does not establish the new diagnostic ordering, incomplete outcome, or equivalence of the full checker to v0.3.0.

### Checking v0.3.0

[Checking.v](../proofs/Checking.v) accepts a mode, a feature set, an optional per-loop rank limit and a source string. Use `checkProgram` or `checkDeclarations` for all extensions with no configured rank limit. A fragment returns no executable procedures. Only `Ready fs` supplies code.

```coq
From Coq Require Import String ZArith.
Require Import Checking CheckingLaws ModelReport.
Open Scope string_scope.

Eval vm_compute in diagnose03 "fn main(){print(1/0);print(unknown);}".
Eval vm_compute in render03 (checkDeclarations "type Digit is int[0..9];").
Eval vm_compute in render03 (check03 Executable core None
  "fn main(){if(false){print(odds {true});}}").
Eval vm_compute in render03 (check03 Executable allFeatures (Some 1%Z)
  "fn main(){for(i in int[1..2]){print(i);}}").
```

The results are `UnknownName` at bytes `[27,34)`, successful fragment checking, `UnsupportedExtension` at `[26,30)` and `Incomplete ResourceLimit` at `[10,13)`. The last example needs two ranks. The optional limit is an admission check on resolvable loop domains after parsing and extension checks. It does not approximate a large loop by a shorter one. The rank cap does not bound the work of constructing domains. The recognizer still uses `64 × (1 + bytes)` as its depth. The public mapping of recognition failure to `SyntaxError` is provisional until sufficiency of that depth is proved. Host memory or stack exhaustion can still interrupt Coq itself.

[DecisionTests.v](../proofs/DecisionTests.v) checks the [30 decision cases](language-specification.md#decision-cases) using 31 complete inputs, with separate programs for both protected initializers. The file contains 84 examples in total. Additional checks cover locations, results, limits, negative cases and behavior after a move. The five original discrepancies have these regression checks.

| Obligation | Observed result | Regression |
| --- | --- | --- |
| Independent errors in successive statements | The declaration-phase failure at `unknown` wins over the earlier division by zero. | `case_order`, `later_unresolved` |
| One transfer of an outer binding | The final rank can move the value without restoring it. The executable completes. | `case_loop1`, `one_move_runs` |
| A second transfer without reinitialization | The second use of `t` fails with `InvalidState` at rank 1. Reinitializing a mutable binding permits another move. | `second_move`, `reinitialized` |
| An unbounded filtered base with no finite cover | `OnlyZero::size` yields `MissingEvidence`. An explicit cover yields 1. | `case_noCover`, `finite_count` |
| Moving a reserved assignment target | `x = x` on a restricted binding yields `OwnershipConflict` at the right-hand occurrence. | `case_move`, `reserved_read` |

#### Correlated branch results

Consider a strict destination `let z: int[0] = x-y;` after a conditional assigning two mutable integers. In the first two rows, projecting the pair onto independent intervals gives the same domains for both variables. Subtracting those intervals yields `[-1..1]` in both cases.

| Values on the two paths | Differences | Decision |
| --- | --- | --- |
| `(1,1)`, `(2,2)` | 0 | Accept |
| `(1,2)`, `(2,1)` | −1, 1 | `ConstraintViolation` |
| `(1,1)`, `(2,1)` | 0, 1 | `MissingEvidence` |

When a joined continuation lacks evidence, `onAlternatives` can check the remaining statements under the two incoming environments. `alternatives_exact` proves that successful specialization requires successful checks on both predecessors and emits the corresponding continuation on each arm. The examples `paired_join`, `crossed_join`, `mixed_join` and `paired_run` check all three decisions and execute both arms of the first case. This refinement is local to a conditional. It does not establish the full reference rules for arbitrary nested joins, shared budgets or recursive calls.

#### Proof boundaries

- The reservation qualification fixtures compare byte-identical Rust and Coq source judgments for a valid reservation, a reversed interval, an invalid guest name and swapped nominal IDs. This comparison pins the primary verdict, code and byte span. The executable suite separately compares KIR interpretation with native `-O0` through `-O3`. It does not claim that the Coq checker executes Rust KIR, LLVM IR or packaged native binaries, nor that the source theorem proves the compiler's aggregate layout implementation.
- [DraftDecisions.v](../proofs/DraftDecisions.v) defines sequential visits with a normal, returned or failed state. [DecisionBridge.v](../proofs/DecisionBridge.v) proves that binary subdivision has the same result for every step function, including early termination. It also proves the closed sum of a single integer interval equals the sum obtained by selecting each rank. The emitter retains operational reads and writes. `parameter_credits_exact` relates the input check to the declared inequalities on the estimated body cost. Correctness of every symbolic summary, cost estimate and environment update remains a separate obligation.
- [Located.v](../proofs/Located.v) proves that erasing coordinates recovers the ordinary scanner and that scalar widths sum to the length of a well-formed UTF-8 encoding. These results do not identify the correct primary construct for every error.
- [DraftOrder.v](../proofs/DraftOrder.v) defines lexicographic precedence and proves uniqueness of the minimum key. [CheckingLaws.v](../proofs/CheckingLaws.v) proves that selection yields exactly that key over the supplied diagnostics. `selected_key_exact` covers body candidates after successful registration. `registration_key_exact` covers a nonempty list of declaration failures when registration fails. Keys compare phase, byte start, byte end, outer-to-inner ranks and code. This theorem requires a candidate list. It does not prove that the producer finds every independent error, recovers every prerequisite or always assigns the right phase or span.
- [ModelReport.v](../proofs/ModelReport.v) gives a first-failure witness for the path list of a closed model, including zero divisors from integer draws. A preceding unavailable result suppresses the note. Files containing an attribute marker receive no path note. Arbitrary captures, user-defined calls and local budgets require a more general trace correspondence.
- [CheckingLaws.v](../proofs/CheckingLaws.v) relates successful executable checks to `sourceDerivation`, successful fragments to declaration and body checks without the entry requirement, and negative executable outcomes after admission to `rejectedAt` and the diagnostic projection. `any_ready_safe` transfers safety and execution agreement. Both judgments still share elaboration operations with the checker.

### Remaining obligations

The [source judgments](#source-judgments-at-a-fixed-depth) share scanning and elaboration operations. In particular, checking a continuation on two predecessors after missing evidence does not retain every predecessor correlation through nested blocks and calls. The resolver only handles some dependency cycles and the diagnostics can use an enclosing construct or the end of the file when the exact source occurrence is unavailable. The [resolved typing theorem](#equivalence-after-resolution) starts after surface choices have been made. Neither theorem identifies a complete source program with an independent derivation for the entire specification.

| Area | Open obligations for source-level equivalence |
| --- | --- |
| Source and static checking | Compose the lexical rules with contextual mode selection, disambiguation, declaration collection, scope resolution and all destinations. Derive the prescribed diagnostic at each failure, including skipped errors and loop flow facts, under the v0.3.0 reference analysis. Prove that all resource interruptions and recognition failures are classified correctly. Show completeness of the candidate set and correctness of all ranking keys. |
| Values and constraints | Prove pattern decoding and parsing for arbitrary source text. Derive canonical keys, dependencies, predicate purity, custom actions and all component constraints from declarations. Connect the mathematical numeric rules to every surface operation and conversion. |
| Statements and calls | Derive all finalization points, argument effects, dynamic loops and early exits from source. Show that decimal grid selection yields the required shortest significant digits in the final bytes and that every aggregate is supplied with correct descriptors and prepared leaves. |
| Ownership and time | Derive path layouts, implicit observations, transfers, corrections, activation histories and remaining counters across all source paths. Prove end-to-end absence of payload disclosure on forbidden observations. |
| Sets, sampling and transitions | Derive representatives, weights, correlated choice trees, family origins, inherited constraints and activation schedules from arbitrary source expressions. Relate the actual entropy provider to a stated probability model when making distributional claims. |
