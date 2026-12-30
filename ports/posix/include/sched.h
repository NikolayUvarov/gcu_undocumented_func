#ifndef _MIND_POSIX_SCHED_H
#define _MIND_POSIX_SCHED_H

#define SCHED_OTHER 0
#define SCHED_FIFO  1
#define SCHED_RR    2

struct sched_param {
    int sched_priority;
};

#ifdef __cplusplus
extern "C" {
#endif

int sched_yield(void);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SCHED_H */
