#ifndef _MIND_PORTS_CURL_EASY_H
#define _MIND_PORTS_CURL_EASY_H

#ifdef __cplusplus
extern "C" {
#endif

CURL *curl_easy_init(void);
CURLcode curl_easy_setopt(CURL *handle, CURLoption option, ...);
CURLcode curl_easy_perform(CURL *handle);
void curl_easy_cleanup(CURL *handle);
CURLcode curl_easy_getinfo(CURL *handle, CURLINFO info, ...);
CURL *curl_easy_duphandle(CURL *handle);
void curl_easy_reset(CURL *handle);
const char *curl_easy_strerror(CURLcode code);

#ifdef __cplusplus
}
#endif

#endif
