/* Signed-package Hub test (`pkghub.elf` in `p650pkg`, 264-KRN-0358 & 650-DEV-0018):
 * verifies `<sys/mind_helper.h>` `mind_spawn_helper`, `mind_program_of`, `mind_ipc_pair`, `mind_shm_create`,
 * cross-process `SCM_RIGHTS` SHM FD passing over `sendmsg`, and `waitpid` exit status collection without `SLOT_CONTROL`. */
#include <errno.h>
#include <fcntl.h>
#include <mind/request.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mind_helper.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE, 32);
MIND_ABOUT("pkghub — signed package helper spawn & IPC/SHM test (650-DEV-0018)");

int main(void) {
    /* 1. Unlisted helper in the same package must be refused with EACCES (`MC-3.11`, `264-KRN-0358`). */
    mind_helper_spawn_t unlisted_spec;
    memset(&unlisted_spec, 0, sizeof(unlisted_spec));
    unlisted_spec.helper_path = "unlisted.elf";
    uint64_t bad_pid = 0;
    errno = 0;
    if (mind_spawn_helper(&unlisted_spec, &bad_pid) != -1 || errno != EACCES) {
        fprintf(stderr, "pkghub: expected EACCES for unlisted helper, got errno=%d\n", errno);
        return 1;
    }

    /* 2. Prepare duplex cross-process IPC pair and initial shared memory object. */
    int ipc_sv[2];
    if (mind_ipc_pair(ipc_sv, O_CLOEXEC) != 0) {
        fprintf(stderr, "pkghub: mind_ipc_pair failed: %s\n", strerror(errno));
        return 1;
    }
    int shm_fd = mind_shm_create(4096, O_CLOEXEC);
    if (shm_fd < 0) {
        fprintf(stderr, "pkghub: mind_shm_create failed: %s\n", strerror(errno));
        return 1;
    }
    char *shm_ptr = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0);
    if (shm_ptr == MAP_FAILED) {
        fprintf(stderr, "pkghub: mmap shm_fd failed\n");
        return 1;
    }
    strcpy(shm_ptr, "SHM-FROM-HUB-OK");

    mind_helper_grant_t grants[2] = {
        { MIND_HELPER_GRANT_IPC_FD, MIND_HELPER_IPC_SLOT_DEFAULT, MIND_CAP_ALL, 0, (uint64_t)ipc_sv[1] },
        { MIND_HELPER_GRANT_SHM_FD, 46U, MIND_CAP_READ | MIND_CAP_WRITE | MIND_CAP_GRANT, 0, (uint64_t)shm_fd },
    };
    mind_helper_spawn_t spec;
    memset(&spec, 0, sizeof(spec));
    spec.helper_path = "phelper.elf";
    spec.args = "--role=worker";
    spec.memory_mib = 16;
    spec.cpu_budget_us = 25000;
    spec.cpu_period_us = 50000;
    spec.grants = grants;
    spec.grant_count = 2;

    uint64_t child_pid = 0;
    if (mind_spawn_helper(&spec, &child_pid) != 0 || child_pid == 0) {
        fprintf(stderr, "pkghub: mind_spawn_helper failed: errno=%d (%s)\n", errno, strerror(errno));
        return 1;
    }
    close(ipc_sv[1]);

    char prog_id[64];
    memset(prog_id, 0, sizeof(prog_id));
    if (mind_program_of(child_pid, prog_id, sizeof(prog_id)) <= 0 ||
        strcmp(prog_id, "p650pkg/phelper") != 0) {
        fprintf(stderr, "pkghub: mind_program_of mismatch: got '%s'\n", prog_id);
        return 1;
    }

    /* 3. Pass a second live SHM buffer over CrossIpc via POSIX sendmsg(SCM_RIGHTS). */
    int live_shm = mind_shm_create(4096, O_CLOEXEC);
    char *live_ptr = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, live_shm, 0);
    if (live_shm < 0 || live_ptr == MAP_FAILED) {
        fprintf(stderr, "pkghub: second mind_shm_create failed\n");
        return 1;
    }
    strcpy(live_ptr, "LIVE-SHM-INIT");

    const char *hello = "PING-HELPER";
    struct iovec siov = { (void *)hello, strlen(hello) };
    union {
        struct cmsghdr hdr;
        unsigned char buf[CMSG_SPACE(sizeof(int))];
    } cmsg_out;
    memset(&cmsg_out, 0, sizeof(cmsg_out));
    struct msghdr smsg;
    memset(&smsg, 0, sizeof(smsg));
    smsg.msg_iov = &siov;
    smsg.msg_iovlen = 1;
    smsg.msg_control = cmsg_out.buf;
    smsg.msg_controllen = sizeof(cmsg_out.buf);
    struct cmsghdr *ch = CMSG_FIRSTHDR(&smsg);
    ch->cmsg_level = SOL_SOCKET;
    ch->cmsg_type = SCM_RIGHTS;
    ch->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(ch), &live_shm, sizeof(int));

    if (sendmsg(ipc_sv[0], &smsg, 0) != (ssize_t)strlen(hello)) {
        fprintf(stderr, "pkghub: CrossIpc sendmsg(SCM_RIGHTS) failed: %s\n", strerror(errno));
        return 1;
    }
    close(live_shm);

    char reply[32];
    memset(reply, 0, sizeof(reply));
    ssize_t n = read(ipc_sv[0], reply, sizeof(reply) - 1);
    close(ipc_sv[0]);
    if (n <= 0 || strcmp(reply, "PONG-FROM-HELPER") != 0) {
        fprintf(stderr, "pkghub: unexpected helper reply (n=%zd): '%s'\n", n, reply);
        return 1;
    }

    /* 4. Collect helper exit code (42) via POSIX waitpid without ambient SLOT_CONTROL. */
    int wstatus = 0;
    pid_t waited = waitpid((pid_t)child_pid, &wstatus, 0);
    if (waited != (pid_t)child_pid || !WIFEXITED(wstatus) || WEXITSTATUS(wstatus) != 42) {
        fprintf(stderr, "pkghub: waitpid mismatch: waited=%d wstatus=0x%x\n", (int)waited, wstatus);
        return 1;
    }

    if (strcmp(shm_ptr, "SHM-FROM-HELPER!") != 0 || strcmp(live_ptr, "SCM-CROSS-PROC!") != 0) {
        fprintf(stderr, "pkghub: shared memory mutation mismatch: '%s' / '%s'\n", shm_ptr, live_ptr);
        return 1;
    }
    munmap(shm_ptr, 4096);
    munmap(live_ptr, 4096);
    close(shm_fd);

    printf("PKG_HELPER_SPAWN_IPC PASS\n");
    return 0;
}
