#ifndef _MIND_PORTS_CURL_MULTI_H
#define _MIND_PORTS_CURL_MULTI_H

#ifdef __cplusplus
extern "C" {
#endif

typedef void CURLM;

typedef enum {
    CURLM_CALL_MULTI_PERFORM = -1,
    CURLM_OK = 0,
    CURLM_BAD_HANDLE = 1,
    CURLM_BAD_EASY_HANDLE = 2,
    CURLM_OUT_OF_MEMORY = 3,
    CURLM_INTERNAL_ERROR = 4,
    CURLM_BAD_SOCKET = 5,
    CURLM_UNKNOWN_OPTION = 6,
    CURLM_ADDED_ALREADY = 7
} CURLMcode;

typedef enum {
    CURLMSG_NONE = 0,
    CURLMSG_DONE = 1
} CURLMSG;

struct CURLMsg {
    CURLMSG msg;
    CURL *easy_handle;
    union {
        void *whatever;
        CURLcode result;
    } data;
};
typedef struct CURLMsg CURLMsg;

struct curl_waitfd {
    int fd;
    short events;
    short revents;
};

CURLM *curl_multi_init(void);
CURLMcode curl_multi_add_handle(CURLM *multi_handle, CURL *curl_handle);
CURLMcode curl_multi_remove_handle(CURLM *multi_handle, CURL *curl_handle);
CURLMcode curl_multi_perform(CURLM *multi_handle, int *running_handles);
CURLMcode curl_multi_poll(
    CURLM *multi_handle,
    struct curl_waitfd extra_fds[],
    unsigned int extra_nfds,
    int timeout_ms,
    int *numfds);
CURLMcode curl_multi_wait(
    CURLM *multi_handle,
    struct curl_waitfd extra_fds[],
    unsigned int extra_nfds,
    int timeout_ms,
    int *numfds);
CURLMsg *curl_multi_info_read(CURLM *multi_handle, int *msgs_in_queue);
CURLMcode curl_multi_cleanup(CURLM *multi_handle);
const char *curl_multi_strerror(CURLMcode code);

#ifdef __cplusplus
}
#endif

#endif
