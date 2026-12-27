# Reservation tutorial

This walkthrough uses the compiler built from the v0.3.0 release branch. It starts from the working clock, constructs a valid reservation, then corrects an interval rejected by the checker.

## Start from the clock {#start-from-clock}

Complete the [first program](/Kakoi/en/learn/clock/) before continuing. A successful `kakoi check` is silent and both execution paths print `Saku 0`.

## Model a reservation {#model-a-reservation}

The complete [reservation source](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/reservation.koi) uses distinct `RoomId` and `UserId` types. `GuestName` combines a length constraint with a pattern. The `Reservation` record applies field constraints before its `where` predicate checks that `start < end`.

```console
$ kakoi run examples/reservation.koi --interpret
confirmed 101 7 Saku 540 600
accepted 101 7 Saku 540 600
rejected
rejected
```

The first two lines are valid constructions. The equal interval and empty guest name are external-shaped `Request` records tested with `in`, so they produce `rejected` instead of aborting the program.

## Correct a rejected interval {#correct-an-interval}

The [reversed interval](https://github.com/Saku0512/Kakoi/blob/release/v0.3.0/examples/rejected/reservation-reversed.koi) assigns `start: 600` and `end: 540` directly to `Reservation`. Checking it exits with status 1 and reports the stable diagnostic code:

```console
$ kakoi check examples/rejected/reservation-reversed.koi --diagnostic-format=json
ConstraintViolation
```

Change the record entries to `start: 540, end: 600`. The half-open interval now has a positive duration and `kakoi check` succeeds without output. Keep the nominal constructors on the matching fields: swapping `RoomId` and `UserId` is a separate `WrongType` error.

## What is verified {#verification-boundary}

The documentation test runs the accepted program and both rejected checks against the matching source compiler. It compares output bytes and JSON diagnostic codes in English and Japanese. Rust/Coq qualification compares the selected source judgments and primary spans; it does not prove the LLVM lowering or every generated executable.
