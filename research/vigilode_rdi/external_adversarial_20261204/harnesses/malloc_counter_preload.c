#define _GNU_SOURCE
#include <dlfcn.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef void *(*malloc_fn_t)(size_t);
typedef void *(*calloc_fn_t)(size_t, size_t);
typedef void *(*realloc_fn_t)(void *, size_t);
typedef void (*free_fn_t)(void *);

static malloc_fn_t real_malloc = NULL;
static calloc_fn_t real_calloc = NULL;
static realloc_fn_t real_realloc = NULL;
static free_fn_t real_free = NULL;

static int g_initialized = 0;
static int g_active = 0;
static uint64_t g_alloc_calls = 0;
static uint64_t g_alloc_bytes = 0;

static unsigned char g_boot_buf[65536] __attribute__((aligned(16)));
static size_t g_boot_off = 0;

static __thread int t_in_hook = 0;
static __thread int t_in_init = 0;

static int is_boot_ptr(const void *ptr) {
    const unsigned char *p = (const unsigned char *)ptr;
    return p >= g_boot_buf && p < g_boot_buf + sizeof(g_boot_buf);
}

static void *boot_alloc(size_t bytes) {
    size_t aligned = (bytes + 15u) & ~(size_t)15u;
    if (aligned == 0) {
        aligned = 16u;
    }
    size_t off = __atomic_fetch_add(&g_boot_off, aligned, __ATOMIC_RELAXED);
    if (off + aligned > sizeof(g_boot_buf)) {
        return NULL;
    }
    void *ptr = g_boot_buf + off;
    memset(ptr, 0, aligned);
    return ptr;
}

static void ensure_init(void) {
    if (__atomic_load_n(&g_initialized, __ATOMIC_ACQUIRE)) {
        return;
    }
    if (t_in_init) {
        return;
    }
    t_in_init = 1;
    void *sym_m = dlsym(RTLD_NEXT, "malloc");
    void *sym_c = dlsym(RTLD_NEXT, "calloc");
    void *sym_r = dlsym(RTLD_NEXT, "realloc");
    void *sym_f = dlsym(RTLD_NEXT, "free");

    malloc_fn_t m = NULL;
    calloc_fn_t c = NULL;
    realloc_fn_t r = NULL;
    free_fn_t f = NULL;
    memcpy(&m, &sym_m, sizeof(m));
    memcpy(&c, &sym_c, sizeof(c));
    memcpy(&r, &sym_r, sizeof(r));
    memcpy(&f, &sym_f, sizeof(f));

    real_malloc = m;
    real_calloc = c;
    real_realloc = r;
    real_free = f;
    __atomic_store_n(&g_initialized, 1, __ATOMIC_RELEASE);
    t_in_init = 0;
}

void vigilode_alloc_counter_reset(void) {
    __atomic_store_n(&g_alloc_calls, 0, __ATOMIC_RELAXED);
    __atomic_store_n(&g_alloc_bytes, 0, __ATOMIC_RELAXED);
}

void vigilode_alloc_counter_set_active(int active) {
    __atomic_store_n(&g_active, active ? 1 : 0, __ATOMIC_SEQ_CST);
}

uint64_t vigilode_alloc_counter_get_calls(void) {
    return __atomic_load_n(&g_alloc_calls, __ATOMIC_SEQ_CST);
}

uint64_t vigilode_alloc_counter_get_bytes(void) {
    return __atomic_load_n(&g_alloc_bytes, __ATOMIC_SEQ_CST);
}

void *malloc(size_t size) {
    if (!__atomic_load_n(&g_initialized, __ATOMIC_ACQUIRE)) {
        if (t_in_init) {
            return boot_alloc(size);
        }
        ensure_init();
    }
    if (!real_malloc) {
        return boot_alloc(size);
    }
    if (!t_in_hook && !t_in_init && __atomic_load_n(&g_active, __ATOMIC_RELAXED)) {
        __atomic_fetch_add(&g_alloc_calls, 1, __ATOMIC_RELAXED);
        __atomic_fetch_add(&g_alloc_bytes, (uint64_t)size, __ATOMIC_RELAXED);
    }
    t_in_hook++;
    void *res = real_malloc(size);
    t_in_hook--;
    return res;
}

void *calloc(size_t nmemb, size_t size) {
    size_t total = 0;
    if (nmemb != 0 && size > SIZE_MAX / nmemb) {
        return NULL;
    }
    total = nmemb * size;

    if (!__atomic_load_n(&g_initialized, __ATOMIC_ACQUIRE)) {
        if (t_in_init) {
            return boot_alloc(total);
        }
        ensure_init();
    }
    if (!real_calloc) {
        return boot_alloc(total);
    }
    if (!t_in_hook && !t_in_init && __atomic_load_n(&g_active, __ATOMIC_RELAXED)) {
        __atomic_fetch_add(&g_alloc_calls, 1, __ATOMIC_RELAXED);
        __atomic_fetch_add(&g_alloc_bytes, (uint64_t)total, __ATOMIC_RELAXED);
    }
    t_in_hook++;
    void *res = real_calloc(nmemb, size);
    t_in_hook--;
    return res;
}

void *realloc(void *ptr, size_t size) {
    if (!__atomic_load_n(&g_initialized, __ATOMIC_ACQUIRE)) {
        if (t_in_init) {
            void *nb = boot_alloc(size);
            if (nb && ptr && is_boot_ptr(ptr)) {
                size_t avail = (size_t)((g_boot_buf + sizeof(g_boot_buf)) - (unsigned char *)ptr);
                memcpy(nb, ptr, size < avail ? size : avail);
            }
            return nb;
        }
        ensure_init();
    }
    if (!real_realloc) {
        return NULL;
    }
    if (!t_in_hook && !t_in_init && __atomic_load_n(&g_active, __ATOMIC_RELAXED)) {
        __atomic_fetch_add(&g_alloc_calls, 1, __ATOMIC_RELAXED);
        __atomic_fetch_add(&g_alloc_bytes, (uint64_t)size, __ATOMIC_RELAXED);
    }
    if (ptr && is_boot_ptr(ptr)) {
        t_in_hook++;
        void *res = real_malloc(size);
        t_in_hook--;
        if (res) {
            size_t avail = (size_t)((g_boot_buf + sizeof(g_boot_buf)) - (unsigned char *)ptr);
            memcpy(res, ptr, size < avail ? size : avail);
        }
        return res;
    }
    t_in_hook++;
    void *res = real_realloc(ptr, size);
    t_in_hook--;
    return res;
}

void free(void *ptr) {
    if (!ptr || is_boot_ptr(ptr)) {
        return;
    }
    if (!__atomic_load_n(&g_initialized, __ATOMIC_ACQUIRE)) {
        if (t_in_init) {
            return;
        }
        ensure_init();
    }
    if (!real_free) {
        return;
    }
    t_in_hook++;
    real_free(ptr);
    t_in_hook--;
}

