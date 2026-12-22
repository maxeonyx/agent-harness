// A disk that is slow, or fails, for the test brain it is preloaded into
// (`LD_PRELOAD`). It reads what to do from files in the directory $DISK:
//
//   slow   each sync of the brain's database, or of its seeds, by any thread
//          but the main one, which commits its records, first waits the
//          seconds it holds
//   fail   each write to the database's log fails with the errno it holds
//          (28: the disk is full; 5: it is broken)
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

static int asked(const char *what) {
    char at[4096];
    int n = 0;
    const char *disk = getenv("DISK");
    if (!disk) return 0;
    snprintf(at, sizeof at, "%s/%s", disk, what);
    FILE *f = fopen(at, "r");
    if (!f) return 0;
    if (fscanf(f, "%d", &n) != 1) n = 0;
    fclose(f);
    return n;
}

static int is(int fd, const char *part) {
    char link[64], path[4096];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t n = readlink(link, path, sizeof path - 1);
    if (n < 0) return 0;
    path[n] = 0;
    return strstr(path, part) != NULL;
}

static void slow(int fd) {
    int kept = errno;
    if (syscall(SYS_gettid) != getpid() && is(fd, "/brain.sqlite")) sleep(asked("slow"));
    errno = kept;
}

static int fails(int fd) {
    int kept = errno, why = is(fd, "/brain.sqlite-wal") ? asked("fail") : 0;
    errno = why ? why : kept;
    return why;
}

#define REAL(name) __typeof__(name) *real = (__typeof__(name) *)dlsym(RTLD_NEXT, #name)

int fsync(int fd) { REAL(fsync); slow(fd); return real(fd); }
int fdatasync(int fd) { REAL(fdatasync); slow(fd); return real(fd); }
ssize_t write(int fd, const void *b, size_t n) { REAL(write); return fails(fd) ? -1 : real(fd, b, n); }
ssize_t pwrite(int fd, const void *b, size_t n, off_t at) { REAL(pwrite); return fails(fd) ? -1 : real(fd, b, n, at); }
ssize_t pwrite64(int fd, const void *b, size_t n, off64_t at) { REAL(pwrite64); return fails(fd) ? -1 : real(fd, b, n, at); }
