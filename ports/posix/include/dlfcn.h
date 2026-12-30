#ifndef _MIND_POSIX_DLFCN_H
#define _MIND_POSIX_DLFCN_H

#define RTLD_LAZY   0x0001
#define RTLD_NOW    0x0002
#define RTLD_LOCAL  0x0000
#define RTLD_GLOBAL 0x0100

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const char *dli_fname;
    void       *dli_fbase;
    const char *dli_sname;
    void       *dli_saddr;
} Dl_info;

/* Returns NULL and populates dlerror() on static-PIE MIND Core (MC-12.3). */
void *dlopen(const char *filename, int flags);
void *dlsym(void *handle, const char *symbol);
int dlclose(void *handle);
char *dlerror(void);
static inline int dladdr(const void *addr, Dl_info *info) { (void)addr; (void)info; return 0; }

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_DLFCN_H */
