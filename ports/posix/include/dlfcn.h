#ifndef _MIND_POSIX_DLFCN_H
#define _MIND_POSIX_DLFCN_H

#define RTLD_LAZY   0x0001
#define RTLD_NOW    0x0002
#define RTLD_LOCAL  0x0000
#define RTLD_GLOBAL 0x0100

#ifdef __cplusplus
extern "C" {
#endif

/* Returns NULL and populates dlerror() on static-PIE MIND Core (MC-12.3). */
void *dlopen(const char *filename, int flags);
void *dlsym(void *handle, const char *symbol);
int dlclose(void *handle);
char *dlerror(void);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_DLFCN_H */
