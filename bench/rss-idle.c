/* Measure what stays resident when a server's blocking pool goes idle.
 *
 * POOL long-lived threads each allocate small objects and a 64 KiB buffer
 * per task. They pass the buffer to one of four workers for a cross-thread
 * free, or free it locally if the inbox is full, then free the small objects.
 *
 * After SECS the pool exits or parks and the workers drain their inboxes.
 * The probe prints RSS under load, after the drain, after IDLE seconds and
 * after one mi_collect(true) if available, then the task count and process
 * CPU time (user plus system, ms).
 *
 * With park=1 the threads block between bursts as runtime workers would.
 * With park=2 each first calls mi_collect(true) if available, as a runtime
 * park hook could. The pool and workers make no allocator calls while idle.
 * If mi_collect is available, RSS_IDLE_PURGER_MS=<n> with n > 0 starts
 * a background thread that calls mi_collect(false) every n ms.
 *
 * usage: rss-idle <pool> <secs> <idle> [park]
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>

enum { WORKERS = 4, INBOX = 64, SMALL = 24, BUF = 64 * 1024 };

typedef struct { pthread_mutex_t mu; void *q[INBOX]; int n; } inbox_t;
static inbox_t g_inbox[WORKERS];
static atomic_int g_stop, g_workers_idle, g_parked;
static int g_park;
static atomic_ulong g_tasks;

extern void mi_collect(int force) __attribute__((weak));

static void *purger(void *arg) {
    useconds_t us = (useconds_t)(size_t)arg * 1000;
    for (;;) { usleep(us); mi_collect(0); }
    return NULL;
}

/* VmRSS in KiB, read without touching the allocator. */
static unsigned long rss_kb(void) {
    const char *key = "VmRSS:";
    char buf[4096];
    int fd = open("/proc/self/status", O_RDONLY);
    if (fd < 0) return 0;
    ssize_t n = read(fd, buf, sizeof buf - 1);
    close(fd);
    if (n <= 0) return 0;
    buf[n] = 0;
    char *p = strstr(buf, key);
    return p ? strtoul(p + strlen(key), NULL, 10) : 0;
}

static void hand_over(unsigned to, void *p) {
    inbox_t *b = &g_inbox[to % WORKERS];
    pthread_mutex_lock(&b->mu);
    if (b->n < INBOX) { b->q[b->n++] = p; p = NULL; }
    pthread_mutex_unlock(&b->mu);
    free(p); /* inbox full: freed here */
}

static void *pool_thread(void *arg) {
    unsigned seed = (unsigned)(size_t)arg * 2654435761u + 1;
    void *small[SMALL];
    unsigned long tasks = 0;
    while (!atomic_load_explicit(&g_stop, memory_order_relaxed)) {
        for (int i = 0; i < SMALL; i++) { /* 24 request sizes, 16 B to 3 KiB */
            size_t n = (size_t)16 << (i / 3);
            n += (n / 4) * (size_t)(i % 3);
            small[i] = malloc(n);
            if (!small[i]) abort();
            memset(small[i], 1, n);
        }
        char *buf = malloc(BUF);
        if (!buf) abort();
        memset(buf, 2, BUF);
        seed = seed * 1103515245u + 12345u;
        hand_over(seed >> 16, buf);
        for (int i = 0; i < SMALL; i++) free(small[i]);
        tasks++;
        usleep(200); /* the blocking call the pool exists for */
    }
    atomic_fetch_add(&g_tasks, tasks);
    if (g_park) {
        if (g_park == 2 && mi_collect) mi_collect(1);
        atomic_fetch_add(&g_parked, 1);
        for (;;) pause(); /* alive, and no allocator call */
    }
    return NULL;
}

static void *worker(void *arg) {
    inbox_t *b = &g_inbox[(size_t)arg];
    void *got[INBOX];
    for (;;) {
        int stop = atomic_load(&g_stop);
        pthread_mutex_lock(&b->mu);
        int n = b->n;
        memcpy(got, b->q, (size_t)n * sizeof got[0]);
        b->n = 0;
        pthread_mutex_unlock(&b->mu);
        for (int i = 0; i < n; i++) free(got[i]);
        if (stop == 2 && n == 0) break; /* no more producers and an empty inbox */
        usleep(100);
    }
    atomic_fetch_add(&g_workers_idle, 1);
    for (;;) pause(); /* alive, and no allocator call */
    return NULL;
}

int main(int argc, char **argv) {
    int pool = argc > 1 ? atoi(argv[1]) : 128;
    int secs = argc > 2 ? atoi(argv[2]) : 5;
    int idle = argc > 3 ? atoi(argv[3]) : 6;
    g_park = argc > 4 ? atoi(argv[4]) : 0;
    if (pool < 1) pool = 1;
    const char *purge_ms = getenv("RSS_IDLE_PURGER_MS");
    if (purge_ms && mi_collect && atoi(purge_ms) > 0) {
        pthread_t p;
        pthread_create(&p, NULL, purger, (void *)(size_t)atoi(purge_ms));
    }
    pthread_t *t = calloc((size_t)pool, sizeof *t);
    pthread_t w;
    if (!t) return 1;
    for (size_t i = 0; i < WORKERS; i++) {
        pthread_mutex_init(&g_inbox[i].mu, NULL);
        pthread_create(&w, NULL, worker, (void *)i);
    }
    for (size_t i = 0; i < (size_t)pool; i++) pthread_create(&t[i], NULL, pool_thread, (void *)i);
    sleep((unsigned)secs);
    unsigned long load = rss_kb();
    atomic_store(&g_stop, 1);
    if (g_park) {
        while (atomic_load(&g_parked) < pool) usleep(1000);
    } else {
        for (int i = 0; i < pool; i++) pthread_join(t[i], NULL);
    }
    atomic_store(&g_stop, 2);
    while (atomic_load(&g_workers_idle) < WORKERS) usleep(1000);
    unsigned long gone = rss_kb();
    sleep((unsigned)idle);
    unsigned long idled = rss_kb();
    unsigned long collected = 0;
    if (mi_collect) { mi_collect(1); collected = rss_kb(); }
    struct rusage ru;
    getrusage(RUSAGE_SELF, &ru);
    unsigned long cpu_ms = (unsigned long)(ru.ru_utime.tv_sec + ru.ru_stime.tv_sec) * 1000 +
                           (unsigned long)(ru.ru_utime.tv_usec + ru.ru_stime.tv_usec) / 1000;
    printf("%lu %lu %lu %lu %lu %lu\n", load, gone, idled, collected, atomic_load(&g_tasks), cpu_ms);
    fflush(stdout);
    _exit(0);
}
