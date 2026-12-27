# Reservation tutorial

## Learning objective {#learning-objective}

Apply nominal identity, component constraints, a record predicate, membership-based input handling, and stable diagnostics in one verified model.

## Start from the clock {#start-from-clock}

Complete [Getting started](/Kakoi/en/learn/getting-started/#first-program) first. A successful `kakoi check` is silent, and both execution paths print `Saku 0`. The reservation uses the same destination-first idea across multiple fields.

## Model a reservation {#model-a-reservation}

The complete [accepted reservation source](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/reservation.koi) separates identifiers, text, time, and external request shape.

```kakoi
type RoomId is int;
type UserId is int;
type GuestName is string[len: 1..40, pattern: /[A-Za-z][A-Za-z ]*/];
type Minute is int[0..1440];
type Reservation is struct {
    room: RoomId;
    user: UserId;
    guest: GuestName;
    start: Minute;
    end: Minute;
} where { value.start < value.end };
```

`RoomId` and `UserId` remain distinct even though both use `int`. `GuestName` combines scalar length with a bounded pattern. Each `Minute` field checks its day boundary before the `Reservation` predicate compares `start` and `end`.

The separate `Request` record mirrors external input with wider field types. `admit` uses `raw in Reservation` as a question: a valid request enters the accepted branch; ordinary invalid input reaches the rejected branch without applying a correction policy.

```console
$ kakoi run examples/reservation.koi --interpret
confirmed 101 7 Saku 540 600
accepted 101 7 Saku 540 600
rejected
rejected
```

The first line is a direct valid construction, and the second is a valid external-shaped request. The equal interval and empty guest name are rejected by membership without aborting the program.

## Correct a rejected interval {#correct-an-interval}

The [rejected reversed interval](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/rejected/reservation-reversed.koi) writes `start: 600` and `end: 540` directly to `Reservation`. Its component types are valid, but the final record predicate is false.

```console
$ kakoi check examples/rejected/reservation-reversed.koi --diagnostic-format=json
ConstraintViolation
```

Change the entries to `start: 540, end: 600`. The half-open stay now has positive duration and `kakoi check` succeeds silently. Keep `RoomId(...)` and `UserId(...)` on their matching fields: swapping them is a separate `WrongType`, not another interval failure.

## Common mistake {#common-mistake}

Do not “fix” the reversed interval by adding a policy that silently changes business input. Decide whether reversal is invalid input, a user-facing validation case, or a deliberate normalization rule, and model that boundary explicitly.

## Exercise {#exercise}

Add a `PartySize` from 1 through 8 and a matching request field. Test valid size 2, invalid size 0 through membership, and a direct invalid construction. Predict the branch or diagnostic before each check.

## What is verified {#verification-boundary}

The documentation verifier runs the accepted program and the rejected JSON check with the matching compiler. It compares output bytes and diagnostic code/span behavior across English and Japanese and exercises the checked program under current runtime rules.

This is evidence for these examples, not a proof of the entire Rust compiler, LLVM lowering, runtime, or every generated executable. The Book marks language features outside the candidate compiler separately.

## Reference {#reference}

See [Types and constraints](/Kakoi/en/reference/language/#types-and-constraints), [Static checking](/Kakoi/en/reference/language/#static-checking), and the [Diagnostics directory](/Kakoi/en/diagnostics/).

## Next chapter {#next}

Finish with [Next steps](/Kakoi/en/learn/next-steps/) to choose between the Book, exact references, tools, conformance records, and roadmap.
