// The world a test brain, its limb and their commands meet, preloaded into
// them (`LD_PRELOAD`): a disk and a clock that go wrong for them alone. The
// file $FAULTS holds what goes wrong now, as three 64-bit integers that its
// writer changes under them:
//
//   0  how far the wall clock is ahead, in ms: a machine that slept
//   1  the errno a write to a file under $FAULTS_DISK fails with: 28, a full disk
//   2  how long a sync of such a file takes, in ms
//
// With $FAULTS_SYNCED set, each file synced under $FAULTS_DISK is copied to
// that directory: all of it that a power cut is sure to leave.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

static volatile int64_t *now;
static const char *disk;
static const char *synced;

__attribute__((constructor)) static void begin(void) {
    const char *at = getenv("FAULTS");
    disk = getenv("FAULTS_DISK");
    synced = getenv("FAULTS_SYNCED");
    int fd = at && disk ? open(at, O_RDONLY | O_CLOEXEC) : -1;
    if (fd < 0) return;
    void *map = mmap(NULL, 24, PROT_READ, MAP_SHARED, fd, 0);
    if (map != MAP_FAILED) now = map;
    close(fd);
}

#define REAL(name) static __typeof__(name) *real; if (!real) real = (__typeof__(name) *)dlsym(RTLD_NEXT, #name)

// The path of `fd` below $FAULTS_DISK, if it is one.
static const char *on_disk(int fd, char *path) {
    char link[64];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t n = readlink(link, path, PATH_MAX - 1);
    if (n <= 0) return NULL;
    path[n] = 0;
    size_t under = strlen(disk);
    return !strncmp(path, disk, under) && path[under] == '/' ? path + under + 1 : NULL;
}

static int full(int fd) {
    char path[PATH_MAX];
    int kept = errno, why = now ? now[1] : 0;
    if (why && !on_disk(fd, path)) why = 0;
    errno = why ? why : kept;
    return why;
}

// Where the synced copy of the file at `path` is, if it is on the disk.
static int copy_of(const char *path, char *to) {
    size_t under = strlen(disk);
    if (!synced || strncmp(path, disk, under) || path[under] != '/') return 0;
    int n = snprintf(to, PATH_MAX, "%s/", synced);
    for (const char *c = path + under + 1; *c && n < PATH_MAX - 1; c++) to[n++] = *c == '/' ? '%' : *c;
    to[n] = 0;
    return 1;
}

static int sync_as(int (*real)(int), int fd) {
    char path[PATH_MAX], to[PATH_MAX], new[PATH_MAX + 32];
    const char *name = now ? on_disk(fd, path) : NULL;
    if (name && now[2]) usleep(now[2] * 1000);
    if (name && now[1]) { errno = now[1]; return -1; }
    int r = real(fd);
    if (r || !name || !synced) return r;
    // Renamed into place, so a kill leaves the old copy or the new.
    copy_of(path, to);
    snprintf(new, sizeof new, "%s.%d.%lx", to, getpid(), (long)pthread_self());
    int in = open(path, O_RDONLY | O_CLOEXEC), out = open(new, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (in >= 0 && out >= 0) {
        while (copy_file_range(in, NULL, out, NULL, 1 << 30, 0) > 0) {}
        syscall(SYS_rename, new, to);
    }
    if (in >= 0) close(in);
    if (out >= 0) close(out);
    return 0;
}

int clock_gettime(clockid_t clock, struct timespec *t) {
    REAL(clock_gettime);
    int r = real(clock, t);
    if (!r && now && (clock == CLOCK_REALTIME || clock == CLOCK_REALTIME_COARSE)) {
        int64_t ns = t->tv_sec * 1000000000LL + t->tv_nsec + now[0] * 1000000LL;
        t->tv_sec = ns / 1000000000LL;
        t->tv_nsec = ns % 1000000000LL;
    }
    return r;
}

int fsync(int fd) { REAL(fsync); return sync_as(real, fd); }
int fdatasync(int fd) { REAL(fdatasync); return sync_as(real, fd); }
ssize_t write(int fd, const void *b, size_t n) { REAL(write); return full(fd) ? -1 : real(fd, b, n); }
ssize_t writev(int fd, const struct iovec *v, int n) { REAL(writev); return full(fd) ? -1 : real(fd, v, n); }
ssize_t pwrite64(int fd, const void *b, size_t n, off64_t at) { REAL(pwrite64); return full(fd) ? -1 : real(fd, b, n, at); }
int unlink(const char *path) {
    REAL(unlink);
    char copy[PATH_MAX];
    if (now && copy_of(path, copy)) real(copy);
    return real(path);
}
int rename(const char *from, const char *to) {
    REAL(rename);
    char a[PATH_MAX], b[PATH_MAX];
    if (now && copy_of(from, a) && copy_of(to, b) && real(a, b)) remove(b);
    return real(from, to);
}
#define OPEN(name) \
    int name(const char *path, int flags, ...) { \
        REAL(name); \
        va_list more; \
        va_start(more, flags); \
        int mode = flags & O_CREAT ? va_arg(more, int) : 0; \
        va_end(more); \
        if (now && now[1] && flags & O_CREAT && !strncmp(path, disk, strlen(disk)) && access(path, F_OK)) { \
            errno = now[1]; \
            return -1; \
        } \
        return real(path, flags, mode); \
    }
OPEN(open)
OPEN(open64)
