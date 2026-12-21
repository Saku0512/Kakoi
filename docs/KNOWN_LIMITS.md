# Known limits for Kakoi compiler @VERSION@

This candidate targets x86-64 Linux with glibc and requires LLVM 19.1.7 and a system C linker driver for native builds. It implements straight-line scalar programs with one executable entry point. General control flow, user functions, patterns, lifetime features, probability and declaration-only checking remain outside this compiler subset.

Compiler work limits can stop a check without deciding source validity. Unsupported features and resource exhaustion are recorded separately. The shared fixture report preserves known differences in diagnostic selection and byte spans. Matching primary diagnostics on the sampled sources provide finite evidence only. Coq checks the formal models. The Rust compiler, LLVM pipeline, system linker and distributed machine code have no end-to-end formal correctness proof.
