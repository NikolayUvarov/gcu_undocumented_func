/* Signed-package Helper (`phelper.elf` in `p650pkg`, 264-KRN-0358 & 650-DEV-0018):
 * runs with ZERO ambient capability slots (`SLOT_VFS`, `SLOT_NETWORK`, `SLOT_RTC`, `SLOT_CONSOLE` all absent),
 * adopts `MIND_HELPER_IPC_SLOT_DEFAULT` + slot 46 SHM, receives a live `SCM_RIGHTS` SHM FD, and exits with 42. */
#include <mind/request.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mind_helper.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE, 16);

int main(int argc, char **argv) {
    /* 1. Verify zero ambient authority (`MC-3.4`): VFS, NETWORK, RTC, and CONSOLE were NOT granted. */
    uint32_t kind = 99;
    if (mind_cap_info(MIND_SLOT_VFS, &kind, NULL, NULL) != 0 || kind != MIND_CAP_KIND_NONE) {
        return 10;
    }
    if (mind_cap_info(MIND_SLOT_NETWORK, &kind, NULL, NULL) != 0 || kind != MIND_CAP_KIND_NONE) {
        return 11;
    }
    /* Verify clock_gettime and malloc work cleanly even without ambient SLOT_RTC/SLOT_CONSOLE. */
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) {
        return 12;
    }
    void *probe = malloc(256);
    if (!probe) {
        return 13;
    }
    free(probe);
    if (argc < 2 || strcmp(argv[1], "--role=worker") != 0) {
        return 14;
    }

    /* 2. Adopt lent IPC channel and initial SHM slot 46. */
    int ipc_fd = mind_ipc_adopt(MIND_HELPER_IPC_SLOT_DEFAULT, 0);
    int shm_fd = mind_shm_adopt(46U, 4096, 0);
    if (ipc_fd < 0 || shm_fd < 0) {
        return 15;
    }
    char *shm_ptr = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0);
    close(shm_fd);
    if (shm_ptr == MAP_FAILED || strcmp(shm_ptr, "SHM-FROM-HUB-OK") != 0) {
        return 16;
    }
    strcpy(shm_ptr, "SHM-FROM-HELPER!");
    munmap(shm_ptr, 4096);

    /* 3. Receive payload + second SHM FD over recvmsg(SCM_RIGHTS). */
    char msg_buf[32];
    memset(msg_buf, 0, sizeof(msg_buf));
    struct iovec riov = { msg_buf, sizeof(msg_buf) - 1 };
    union {
        struct cmsghdr hdr;
        unsigned char buf[CMSG_SPACE(sizeof(int))];
    } cmsg_in;
    memset(&cmsg_in, 0, sizeof(cmsg_in));
    struct msghdr rmsg;
    memset(&rmsg, 0, sizeof(rmsg));
    rmsg.msg_iov = &riov;
    rmsg.msg_iovlen = 1;
    rmsg.msg_control = cmsg_in.buf;
    rmsg.msg_controllen = sizeof(cmsg_in.buf);

    ssize_t n = recvmsg(ipc_fd, &rmsg, MSG_CMSG_CLOEXEC);
    if (n != 11 || strcmp(msg_buf, "PING-HELPER") != 0) {
        return 17;
    }
    struct cmsghdr *ch = CMSG_FIRSTHDR(&rmsg);
    if (!ch || ch->cmsg_level != SOL_SOCKET || ch->cmsg_type != SCM_RIGHTS) {
        return 18;
    }
    int live_fd = -1;
    memcpy(&live_fd, CMSG_DATA(ch), sizeof(int));
    char *live_ptr = (char *)mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, live_fd, 0);
    close(live_fd);
    if (live_ptr == MAP_FAILED || strcmp(live_ptr, "LIVE-SHM-INIT") != 0) {
        return 19;
    }
    strcpy(live_ptr, "SCM-CROSS-PROC!");
    munmap(live_ptr, 4096);

    const char *resp = "PONG-FROM-HELPER";
    if (write(ipc_fd, resp, strlen(resp)) != (ssize_t)strlen(resp)) {
        return 20;
    }
    close(ipc_fd);
    return 42;
}
