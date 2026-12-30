#ifndef _MIND_POSIX_SYS_MIND_HELPER_H
#define _MIND_POSIX_SYS_MIND_HELPER_H

#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Fixed application capability slots (common/abi.rs, ABI 54). */
#define MIND_SLOT_INIT            1U
#define MIND_SLOT_RTC             2U
#define MIND_SLOT_VFS             3U
#define MIND_SLOT_AUDIO           4U
#define MIND_SLOT_LOADER          5U
#define MIND_SLOT_TTS             6U
#define MIND_SLOT_FILE            7U
#define MIND_SLOT_WINDOW          8U
#define MIND_SLOT_CONSOLE         9U
#define MIND_SLOT_SYSINFO        10U
#define MIND_SLOT_LIFECYCLE      11U
#define MIND_SLOT_LOG            12U
#define MIND_SLOT_DISPLAY        15U
#define MIND_SLOT_NETWORK        18U
#define MIND_SLOT_NETPOLICY      19U
#define MIND_SLOT_TLS            20U
#define MIND_SLOT_PARSE          28U
#define MIND_SLOT_CLIPBOARD      31U
#define MIND_SLOT_OWN            39U
#define MIND_SLOT_SECRETS        40U
#define MIND_SLOT_STOREFS        42U
#define MIND_SLOT_DYNAMIC        49U

/* Default non-colliding fixed slot base for a lent cross-process IPC channel (uses base, base+1, base+2). */
#define MIND_HELPER_IPC_SLOT_DEFAULT 43U

/* Capability rights mask bits (common/abi.rs). */
#define MIND_CAP_READ   (1U << 0)
#define MIND_CAP_WRITE  (1U << 1)
#define MIND_CAP_GRANT  (1U << 2)
#define MIND_CAP_KEEP   (1U << 3)
#define MIND_CAP_BADGE  (1U << 4)
#define MIND_CAP_ALL    0xFFU

/* Capability kinds returned by mind_cap_info (common/abi.rs). */
#define MIND_CAP_KIND_NONE      0U
#define MIND_CAP_KIND_ENDPOINT  1U
#define MIND_CAP_KIND_MEMORY    2U

/* Grant entry kinds for mind_spawn_helper (`loader.wit` 1.13.0 `begin-helper`). */
#define MIND_HELPER_GRANT_SLOT      1U /* Copy caller's fixed slot `src` into child `dst_slot`. */
#define MIND_HELPER_GRANT_ENDPOINT  2U /* Copy caller's endpoint handle `src` into child `dst_slot`. */
#define MIND_HELPER_GRANT_MEMORY    3U /* Copy caller's memory handle `src` into child `dst_slot`. */
#define MIND_HELPER_GRANT_IPC_FD    4U /* Lend `mind_ipc_pair` fd `src` into child slots `dst_slot..dst_slot+2`. */
#define MIND_HELPER_GRANT_SHM_FD    5U /* Lend `shm_open`/`mind_shm_create` fd `src` into child `dst_slot`. */

/* Spawn flags for mind_helper_spawn_t.flags. */
#define MIND_HELPER_NO_WATCH  (1U << 0)

typedef struct mind_helper_grant {
    uint8_t kind;
    uint8_t dst_slot;
    uint8_t rights;
    uint8_t reserved;
    uint64_t src;
} mind_helper_grant_t;

typedef struct mind_helper_spawn {
    const char *helper_path;
    const char *args;
    uint16_t memory_mib;
    uint16_t flags;
    uint32_t cpu_budget_us;
    uint32_t cpu_period_us;
    const mind_helper_grant_t *grants;
    size_t grant_count;
} mind_helper_spawn_t;

int mind_spawn_helper(const mind_helper_spawn_t *spec, uint64_t *out_pid);
uint64_t mind_wait_helper(uint64_t pid, int *wstatus, int options);
int mind_stop_helper(uint64_t pid);
int mind_program_of(uint64_t pid, char *buf, size_t buflen);

int mind_ipc_pair(int sv[2], int flags);
int mind_ipc_adopt(uint8_t base_slot, int flags);
int mind_shm_create(size_t size, int flags);
int mind_shm_adopt(uint8_t slot, size_t visible_size, int flags);

int mind_cap_info(uint64_t slot_or_handle, uint32_t *out_kind, uint32_t *out_rights, uint64_t *out_size);
int mind_endpoint_create(uint64_t *out_handle);
int mind_cap_mint(uint64_t handle, uint8_t rights, uint64_t *out_handle);
int mind_cap_drop(uint64_t handle);
int mind_shm_alloc(size_t bytes, void **out_addr, uint64_t *out_cap);
int mind_shm_map_slot(uint8_t slot, int prot, void **out_addr, size_t *out_len);
int mind_ipc_send(uint64_t ep_handle, uint64_t cap_handle, uint8_t cap_rights, uint64_t d0, uint64_t d1, uint32_t timeout_ms);
int mind_ipc_call(uint64_t ep_handle, uint64_t cap_handle, uint8_t cap_rights, uint64_t in_d0, uint64_t in_d1, uint64_t *out_d0, uint64_t *out_d1, uint32_t timeout_ms);
int mind_ipc_recv(uint64_t ep_handle, uint8_t recv_slot, uint64_t *out_sender, uint32_t *out_badge, uint32_t *out_flags, uint64_t *out_d0, uint64_t *out_d1, uint32_t timeout_ms);
int mind_ipc_reply(uint64_t cap_handle, uint8_t cap_rights, uint64_t d0, uint64_t d1);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SYS_MIND_HELPER_H */
