#ifndef AERO_EMBED_H
#define AERO_EMBED_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct AeroViewHandle AeroViewHandle;

AeroViewHandle* aero_view_new(uint32_t width, uint32_t height);
void aero_view_free(AeroViewHandle* handle);
void aero_view_navigate(AeroViewHandle* handle, const char* url_utf8);
void aero_view_render_argb(AeroViewHandle* handle, uint32_t* pixels, size_t len);
void aero_view_click(AeroViewHandle* handle, int32_t x, int32_t y);
size_t aero_view_copy_url(const AeroViewHandle* handle, uint8_t* out_buf, size_t out_cap);

#ifdef __cplusplus
}
#endif

#endif /* AERO_EMBED_H */
