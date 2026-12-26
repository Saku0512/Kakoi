# Diagnostics

Use `kakoi check FILE --diagnostic-format=json` for stable machine-readable records. The JSON `code` and byte span are compatibility fields; human wording may change. Add `--lang ja` for Japanese text diagnostics. JSON remains language-independent.

## ConstraintViolation {#constraint-violation}

The value cannot be written to the destination constraint. Check the destination range, text conditions or `where` predicate. In the reservation tutorial, change the reversed interval to `start: 540, end: 600`.

## WrongType {#wrong-type}

The source and destination types are incompatible. Nominal types stay distinct even when their underlying values match. Construct `RoomId(101)` for `room` and `UserId(7)` for `user`; do not swap them.

## ResourceLimit {#resource-limit}

The compiler reached a work limit before deciding the program. Exit status 4 is incomplete checking, not a source rejection. Reduce the input or analysis complexity and report a reproducible case if ordinary source reaches this limit.

## Other codes {#other-codes}

`InvalidToken` and `SyntaxError` cover scanning and grammar failures. `InvalidDeclaration`, `DependencyCycle` and `UnknownType` cover declarations. `InvalidOperation`, `InvalidPolicy`, `MissingEvidence`, `PredicateError` and `MissingReturn` cover later checks. `UnsupportedCore` identifies a valid core feature outside this compiler release. Run `kakoi explain CODE` for the offline reference.
