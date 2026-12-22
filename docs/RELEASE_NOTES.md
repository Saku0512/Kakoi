# Kakoi compiler @VERSION@

Tested revision `@SHA@`. Language edition v0.3.0, scalar subset, no extensions.

This Linux x86-64 build includes the Kakoi driver, compiler and matching static runtime. It supports conditional branches, finite integer loops, short-circuit Boolean expressions, nominal scalar types, checked ranges, integer set operations and metadata, scalar membership, explicit `wrap`, `clamp` and `bounce` policies, arbitrary-precision integers, Unicode scalar characters and UTF-8 strings. Character ranges use scalar order. String conditions can combine scalar counts, byte counts, prefixes and suffixes. Native builds use LLVM 19.1.7 and a C linker driver. The tested baseline is Debian 13 x86-64 with glibc 2.41. After installation, use `kakoi doctor` to verify prerequisites and `kakoi run examples/clock.koi` from the extracted directory to check the example.

`kakoi check` tracks possible values across guards and joins for single integer and Boolean draws. Both engines sample uniformly from distinct values of finite nonempty integer sets and Boolean types. Linux supplies random bytes through /dev/urandom. Leave `KAKOI_TEST_RANKS` unset outside tests. Counted draws and seeded replay remain unsupported.

Verify the archive against its SHA-256 file before extracting it. Read INSTALL.md in the archive for the tested system and upgrade instructions. See KNOWN_LIMITS.md for compatibility and proof boundaries. The attached candidate manifest, logs and shared fixture report identify the tested revision and results.
