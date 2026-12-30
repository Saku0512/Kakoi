/* Equivalent nonnegative bounded-policy arithmetic, not arbitrary precision. */
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    char *end;
    uint64_t value = strtoull(argv[1], &end, 10);
    if (*end || value > 1000000) return 2;
    unsigned long iterations = strtoul(argv[2], &end, 10);
    if (*end || iterations == 0) return 2;
    for (unsigned long i = 0; i < iterations; ++i) {
        __uint128_t exact = (__uint128_t)value * 1664525u + 1013904223u;
        value = (uint64_t)(exact % 1000001u);
    }
    printf("%" PRIu64 "\n", value);
    return 0;
}
