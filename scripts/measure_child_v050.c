/* Per-child timing and RSS without charging the Python oracle's address space. */
#define _DEFAULT_SOURCE
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    int out = open(argv[1], O_WRONLY | O_CREAT | O_TRUNC, 0600);
    int err = open(argv[2], O_WRONLY | O_CREAT | O_TRUNC, 0600);
    int metrics = open(argv[3], O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (out < 0 || err < 0 || metrics < 0) return 2;
    posix_spawn_file_actions_t actions;
    if (posix_spawn_file_actions_init(&actions) != 0) return 2;
    if (posix_spawn_file_actions_adddup2(&actions, out, STDOUT_FILENO) != 0 ||
        posix_spawn_file_actions_adddup2(&actions, err, STDERR_FILENO) != 0) return 2;
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    pid_t pid;
    int error = posix_spawnp(&pid, argv[4], &actions, NULL, argv + 4, environ);
    posix_spawn_file_actions_destroy(&actions);
    if (error != 0) return 2;
    int status;
    struct rusage usage;
    if (wait4(pid, &status, 0, &usage) != pid) return 2;
    clock_gettime(CLOCK_MONOTONIC, &end);
    double elapsed = (end.tv_sec - start.tv_sec) * 1000.0 +
                     (end.tv_nsec - start.tv_nsec) / 1000000.0;
    dprintf(metrics, "{\"wall_ms\":%.6f,\"peak_rss_kib\":%ld}\n", elapsed, usage.ru_maxrss);
    close(out);
    close(err);
    close(metrics);
    if (WIFEXITED(status)) return WEXITSTATUS(status);
    return 128 + WTERMSIG(status);
}
