#ifndef _MIND_LIBUNWIND_H_
#define _MIND_LIBUNWIND_H_

/* First-party local stack-cursor `<libunwind.h>` header (`ports/libunwind/`, 650-DEV-0013). */

#include <stddef.h>
#include <stdint.h>
#include <unwind.h>

#ifdef __cplusplus
extern "C" {
#endif

#define UNW_VERSION_MAJOR 1
#define UNW_VERSION_MINOR 8
#define UNW_VERSION       0x0108

typedef enum {
    UNW_ESUCCESS      =  0,
    UNW_EUNSPEC       = -6540,
    UNW_ENOMEM        = -6541,
    UNW_EBADREG       = -6542,
    UNW_EREADONLYREG  = -6543,
    UNW_ESTOPUNWIND   = -6544,
    UNW_EINVALIDIP    = -6545,
    UNW_EBADFRAME     = -6546,
    UNW_EINVAL        = -6547,
    UNW_EBADVERSION   = -6548,
    UNW_ENOINFO       = -6549
} unw_error_t;

#define UNW_REG_IP (-1)
#define UNW_REG_SP (-2)

#define UNW_X86_64_RBP 6
#define UNW_X86_64_RSP 7
#define UNW_X86_64_RIP 16

#define UNW_AARCH64_X29 29
#define UNW_AARCH64_X30 30
#define UNW_AARCH64_SP  31
#define UNW_AARCH64_PC  32

typedef uintptr_t unw_word_t;
typedef int       unw_regnum_t;

typedef struct unw_context_t {
    uint64_t data[8];
} unw_context_t;

typedef struct unw_cursor_t {
    uint64_t data[8];
} unw_cursor_t;

typedef struct unw_proc_info_t {
    unw_word_t start_ip;
    unw_word_t end_ip;
    unw_word_t lsda;
    unw_word_t handler;
    unw_word_t gp;
    unw_word_t flags;
    int        format;
    int        unwind_info_size;
    void      *unwind_info;
} unw_proc_info_t;

int unw_getcontext(unw_context_t *ucp);
int unw_init_local(unw_cursor_t *cursor, unw_context_t *ucp);
int unw_step(unw_cursor_t *cursor);
int unw_get_reg(unw_cursor_t *cursor, unw_regnum_t regnum, unw_word_t *valp);
int unw_set_reg(unw_cursor_t *cursor, unw_regnum_t regnum, unw_word_t val);
int unw_get_proc_info(unw_cursor_t *cursor, unw_proc_info_t *pip);
int unw_get_proc_name(unw_cursor_t *cursor, char *bufp, size_t len, unw_word_t *offp);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_LIBUNWIND_H_ */
