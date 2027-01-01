/* Count successful allocator requests in a measured glibc child process.
 * The benchmark runs this preload in separate executions from timing/RSS.
 * Calls during process startup are included equally for base and candidate.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

extern void *__libc_malloc(size_t);
extern void *__libc_calloc(size_t, size_t);
extern void *__libc_realloc(void *, size_t);
extern void *__libc_memalign(size_t, size_t);

static _Atomic unsigned long long malloc_calls;
static _Atomic unsigned long long calloc_calls;
static _Atomic unsigned long long realloc_calls;
static _Atomic unsigned long long aligned_calls;

void *malloc(size_t size) {
    void *result = __libc_malloc(size);
    if (result) atomic_fetch_add_explicit(&malloc_calls, 1, memory_order_relaxed);
    return result;
}

void *calloc(size_t count, size_t size) {
    void *result = __libc_calloc(count, size);
    if (result) atomic_fetch_add_explicit(&calloc_calls, 1, memory_order_relaxed);
    return result;
}

void *realloc(void *ptr, size_t size) {
    void *result = __libc_realloc(ptr, size);
    if (result) atomic_fetch_add_explicit(&realloc_calls, 1, memory_order_relaxed);
    return result;
}

void *aligned_alloc(size_t alignment, size_t size) {
    if (!alignment || size % alignment) {
        errno = EINVAL;
        return NULL;
    }
    void *result = __libc_memalign(alignment, size);
    if (result) atomic_fetch_add_explicit(&aligned_calls, 1, memory_order_relaxed);
    return result;
}

int posix_memalign(void **ptr, size_t alignment, size_t size) {
    if (alignment < sizeof(void *) || (alignment & (alignment - 1))) return EINVAL;
    void *result = __libc_memalign(alignment, size);
    if (!result) return ENOMEM;
    *ptr = result;
    atomic_fetch_add_explicit(&aligned_calls, 1, memory_order_relaxed);
    return 0;
}

__attribute__((destructor)) static void report_allocations(void) {
    const char *path = getenv("KAKOI_ALLOC_METRICS");
    if (!path) return;
    unsigned long long m = atomic_load_explicit(&malloc_calls, memory_order_relaxed);
    unsigned long long c = atomic_load_explicit(&calloc_calls, memory_order_relaxed);
    unsigned long long r = atomic_load_explicit(&realloc_calls, memory_order_relaxed);
    unsigned long long a = atomic_load_explicit(&aligned_calls, memory_order_relaxed);
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (fd < 0) return;
    dprintf(fd, "{\"malloc\":%llu,\"calloc\":%llu,\"realloc\":%llu,"
            "\"aligned\":%llu,\"total\":%llu}\n", m, c, r, a, m + c + r + a);
    close(fd);
}
