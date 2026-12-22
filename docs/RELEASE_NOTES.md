# Kakoi compiler @VERSION@

Tested revision `@SHA@`. Language edition v0.3.0, scalar subset, no extensions.

This Linux x86-64 build includes the Kakoi driver, compiler and matching static runtime. It supports conditional branches, finite integer loops, short-circuit Boolean expressions, nominal scalar types, checked ranges, integer set operations and metadata, scalar membership, explicit `wrap`, `clamp` and `bounce` policies, arbitrary-precision integers, Unicode scalar characters and UTF-8 strings. Character ranges use scalar order. String conditions can combine scalar counts, byte counts, prefixes and suffixes. Native builds use LLVM 19.1.7 and a C linker driver. The tested baseline is Debian 13 x86-64 with glibc 2.41. After installation, use `kakoi doctor` to verify prerequisites and `kakoi run examples/clock.koi` from the extracted directory to check the example.

`kakoi check` tracks possible values across guards and joins for single integer and Boolean draws. By default, both engines use /dev/urandom to sample uniformly from the distinct values of finite nonempty integer sets and Boolean types. Seeded replay is deterministic. Across all seeds, at most 2⁶⁴ different first draws are possible, even for a larger population. Use `kakoi run examples/battle.koi --seed 2026` to replay the five-turn demo with 7 HP left. A seed is an unsigned decimal 64-bit integer and takes precedence over the test-only `KAKOI_TEST_RANKS`. Replay requires the same program, compiler version and matching runtime. Counted draws and recorded choice traces remain unsupported.

Use `kakoi check FILE --lang ja` for Japanese text diagnostics and `kakoi explain CODE` for an offline explanation and example. English remains the default and JSON diagnostics stay in English.

Use `kakoi fmt --check examples/clock.koi` to check formatting. Exit 6 means the layout would change. Without `--check`, a path is formatted in place and standard input is formatted to standard output. Use `kakoi repl` for interactive scalar entries. Earlier prints and draws run once. A failed entry leaves the previous bindings intact. Use `:reset` to clear the session and `:quit` to exit.

The archive includes English and Japanese walkthroughs in `docs/guide.md` and `docs/guide.ja.md`. Run them from the extracted root. The compatibility matrix in `docs/compatibility.md` lists platform limits, CLI exit statuses and the version 1 JSON Lines contract. Additional functions, aggregates, counted draws and extensions remain outside this compiler release.

Verify the archive against its SHA-256 file before extracting it. Read INSTALL.md in the archive for the tested system and upgrade instructions. See KNOWN_LIMITS.md for compatibility and proof boundaries. The attached candidate manifest, logs and shared fixture report identify the tested revision and results.
