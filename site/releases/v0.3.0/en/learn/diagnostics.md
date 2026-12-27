# Reading diagnostics

## Learning objective {#learning-objective}

Classify a rejected program, preserve the first useful diagnostic, and choose a fix that supplies the missing value, type, or proof rather than hiding the error.

## Four distinctions that guide a fix {#diagnostic-kinds}

- `ConstraintViolation` means a value, or every possible candidate at that write, lies outside a destination constraint. Change the value, destination, or eligible policy.
- `MissingEvidence` means the checker cannot prove a required fact and cannot classify the operation as definitely invalid. Add an annotation, unchanged membership guard, or simpler domain that provides evidence.
- `WrongType` means base categories, nominal identities, or invariant component types are incompatible. Use the correct destination or an intentional constructor with `base`; widening a range does not repair identity.
- `ResourceLimit` means checking was incomplete after exhausting a documented work budget. It is not evidence that the program is valid or invalid. Simplify the analysis or raise/report the limit where supported.

Unsupported syntax or a disabled extension is different again: the language edition may define a feature the selected compiler cannot execute.

## Read location, code, detail, and hint {#diagnostic-shape}

Text diagnostics show the file, line, column, stable code, byte span, source excerpt, details, and often a hint. `--diagnostic-format=json` emits one machine-readable record on stderr. A rejected check exits 1; an unsupported core feature exits 3; a resource limit exits 4. Driver and usage failures have separate statuses.

```text
example.koi:4:9: ConstraintViolation [bytes 97..101]: ...
  |     let file: FileId = "id-🐚.koi";
  |         ^^^^
```

Use `kakoi explain ConstraintViolation` to retrieve the offline explanation and a checkable example. Codes are case-sensitive.

This intentionally rejected program has one strict destination failure and must report `ConstraintViolation`.

```kakoi
type Hour is int[0..23];

fn main() {
    let hour: Hour = 24;
    print(hour);
}
```

## Static failure versus runtime guard {#static-and-runtime}

A known-invalid strict write is rejected before execution. If some runtime candidates could succeed and the specification permits a dynamic check, the program can start and stop only on an actual failure. A membership guard is preferable when rejection is ordinary input handling: it narrows the unchanged candidate without invoking a policy.

Primary diagnostic ordering is deterministic. Fix the first structural or earlier-source failure before interpreting later messages; one error can prevent the checker from establishing facts needed downstream.

## A disciplined repair loop {#repair-loop}

1. Confirm compiler and language edition.
2. Run `kakoi check FILE` without execution.
3. Read the stable code and highlighted destination.
4. Compare the candidate's type, nominal identity, domain, and component types with that destination.
5. Apply the smallest semantic fix, then check again.
6. Use JSON output in automation and `kakoi explain CODE` when working offline.

## Common mistake {#common-mistake}

Do not respond to `MissingEvidence` by adding an arbitrary corrective policy. The issue is an absent proof, and a policy may be ineligible or change the model. Supply evidence or state the intended boundary explicitly.

## Exercise {#exercise}

For each of the four codes above, write one sentence describing what the compiler knows and one different repair that would be inappropriate. Then classify a swapped `RoomId`/`UserId` and a reversed reservation interval.

## Reference {#reference}

See [Static checking](/Kakoi/en/reference/language/#static-checking), [Conformance and limits](/Kakoi/en/reference/language/#conformance-and-limits), and the [Diagnostics directory](/Kakoi/en/diagnostics/).

## Next chapter {#next}

Apply the workflow in the [Reservation tutorial](/Kakoi/en/learn/reservation/).
