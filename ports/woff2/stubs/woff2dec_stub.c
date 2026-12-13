#include <stddef.h>
#include <stdint.h>

extern int woff2_convert_to_ttf_alloc(
    const uint8_t *src_data,
    size_t src_len,
    uint8_t **out_buf,
    size_t *out_len);

extern void __mind_posix_set_woff2_hook(uintptr_t fn_ptr);

__attribute__((constructor))
void __mind_woff2dec_register_hook(void) {
    __mind_posix_set_woff2_hook((uintptr_t)&woff2_convert_to_ttf_alloc);
}
