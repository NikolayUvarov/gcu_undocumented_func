#ifndef _MIND_POSIX_PTHREAD_H
#define _MIND_POSIX_PTHREAD_H

#include <sched.h>
#include <stdint.h>
#include <sys/types.h>
#include <time.h>

#define PTHREAD_KEYS_MAX              128
#define PTHREAD_DESTRUCTOR_ITERATIONS 4

#define PTHREAD_MUTEX_NORMAL     0
#define PTHREAD_MUTEX_RECURSIVE  1
#define PTHREAD_MUTEX_ERRORCHECK 2
#define PTHREAD_MUTEX_DEFAULT    PTHREAD_MUTEX_NORMAL

#define PTHREAD_ONCE_INIT 0
#define PTHREAD_MUTEX_INITIALIZER { 0, 0U }
#define PTHREAD_COND_INITIALIZER  { 0U }
#define PTHREAD_RWLOCK_INITIALIZER { 0 }

typedef struct {
    int kind;
} pthread_mutexattr_t;

typedef struct {
    int kind;
    uint32_t count;
} pthread_mutex_t;

typedef struct {
    uint32_t seq;
} pthread_cond_t;

typedef struct {
    int32_t state;
} pthread_rwlock_t;

typedef struct {
    unsigned long stacksize;
    int detachstate;
} pthread_attr_t;
typedef struct {
    int clock_id;
} pthread_condattr_t;
typedef struct {
    int pshared;
} pthread_rwlockattr_t;

#define PTHREAD_CREATE_JOINABLE 0
#define PTHREAD_CREATE_DETACHED 1
#define PTHREAD_PROCESS_PRIVATE 0
#define PTHREAD_PROCESS_SHARED  1

#ifdef __cplusplus
extern "C" {
#endif

static inline int pthread_attr_init(pthread_attr_t *attr) { if (attr) { attr->stacksize = 0; attr->detachstate = 0; } return 0; }
static inline int pthread_attr_destroy(pthread_attr_t *attr) { (void)attr; return 0; }
static inline int pthread_attr_setstacksize(pthread_attr_t *attr, unsigned long sz) { if (attr) attr->stacksize = sz; return 0; }
static inline int pthread_attr_getstacksize(const pthread_attr_t *attr, unsigned long *sz) { if (sz) *sz = attr ? attr->stacksize : (8UL << 20); return 0; }
static inline int pthread_attr_setdetachstate(pthread_attr_t *attr, int st) { if (attr) attr->detachstate = st; return 0; }

static inline int pthread_condattr_init(pthread_condattr_t *attr) { if (attr) attr->clock_id = 0; return 0; }
static inline int pthread_condattr_destroy(pthread_condattr_t *attr) { (void)attr; return 0; }
static inline int pthread_condattr_setclock(pthread_condattr_t *attr, clockid_t clk) { if (attr) attr->clock_id = (int)clk; return 0; }

static inline int pthread_rwlockattr_init(pthread_rwlockattr_t *attr) { if (attr) attr->pshared = 0; return 0; }
static inline int pthread_rwlockattr_destroy(pthread_rwlockattr_t *attr) { (void)attr; return 0; }
static inline int pthread_rwlockattr_setpshared(pthread_rwlockattr_t *attr, int p) { if (attr) attr->pshared = p; return 0; }

static inline int pthread_setname_np(pthread_t thread, const char *name) { (void)thread; (void)name; return 0; }
static inline int pthread_getname_np(pthread_t thread, char *buf, unsigned long len) { (void)thread; if (buf && len) buf[0] = '\0'; return 0; }
static inline int pthread_setschedparam(pthread_t thread, int policy, const struct sched_param *param) { (void)thread; (void)policy; (void)param; return 0; }
static inline int pthread_mutexattr_setpshared(pthread_mutexattr_t *attr, int pshared) { (void)attr; (void)pshared; return 0; }

pthread_t pthread_self(void);
int pthread_equal(pthread_t t1, pthread_t t2);
int pthread_once(pthread_once_t *once_control, void (*init_routine)(void));

int pthread_mutexattr_init(pthread_mutexattr_t *attr);
int pthread_mutexattr_destroy(pthread_mutexattr_t *attr);
int pthread_mutexattr_settype(pthread_mutexattr_t *attr, int type);

int pthread_mutex_init(pthread_mutex_t *mutex, const pthread_mutexattr_t *attr);
int pthread_mutex_destroy(pthread_mutex_t *mutex);
int pthread_mutex_lock(pthread_mutex_t *mutex);
int pthread_mutex_trylock(pthread_mutex_t *mutex);
int pthread_mutex_unlock(pthread_mutex_t *mutex);

int pthread_cond_init(pthread_cond_t *cond, const pthread_condattr_t *attr);
int pthread_cond_destroy(pthread_cond_t *cond);
int pthread_cond_signal(pthread_cond_t *cond);
int pthread_cond_broadcast(pthread_cond_t *cond);
int pthread_cond_wait(pthread_cond_t *cond, pthread_mutex_t *mutex);
int pthread_cond_timedwait(pthread_cond_t *cond, pthread_mutex_t *mutex, const struct timespec *abstime);

int pthread_rwlock_init(pthread_rwlock_t *rwlock, const pthread_rwlockattr_t *attr);
int pthread_rwlock_destroy(pthread_rwlock_t *rwlock);
int pthread_rwlock_rdlock(pthread_rwlock_t *rwlock);
int pthread_rwlock_tryrdlock(pthread_rwlock_t *rwlock);
int pthread_rwlock_wrlock(pthread_rwlock_t *rwlock);
int pthread_rwlock_trywrlock(pthread_rwlock_t *rwlock);
int pthread_rwlock_unlock(pthread_rwlock_t *rwlock);

int pthread_key_create(pthread_key_t *key, void (*destructor)(void *));
int pthread_key_delete(pthread_key_t key);
int pthread_setspecific(pthread_key_t key, const void *value);
void *pthread_getspecific(pthread_key_t key);

/* Returns ENOSYS in 650-DEV-0002 Phase A until KRN lands shared-address-space threads + PT_TLS (MC-12.3). */
int pthread_create(pthread_t *thread, const pthread_attr_t *attr, void *(*start_routine)(void *), void *arg);
int pthread_join(pthread_t thread, void **retval);
int pthread_detach(pthread_t thread);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_PTHREAD_H */
