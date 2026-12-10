// C-интерфейс Rust-ядра плеера (src/ios.rs).
#ifndef MATRIX_PLAYER_H
#define MATRIX_PLAYER_H
#include <stdint.h>
#include <stddef.h>

typedef struct MpPlayer MpPlayer;

typedef struct MpHost {
    void *user;
    int64_t (*load)(void *, const char *);
    void (*play)(void *);
    void (*pause)(void *);
    void (*seek)(void *, uint32_t, int32_t);
    uint32_t (*position)(void *);
    int32_t (*finished)(void *);
    void (*volume)(void *, uint32_t);
    float (*level)(void *);
    void (*equalizer)(void *, const int8_t *);
    void (*prepare)(void *, const char *);
    int32_t (*measure)(void *, const char *, int32_t, int32_t);
    int32_t (*decode)(void *, const uint8_t *, size_t, uint32_t *);
} MpHost;

MpPlayer *mp_create(const MpHost *host, const char *dir);
void mp_destroy(MpPlayer *p);
void mp_save(MpPlayer *p);
uint32_t mp_tick(MpPlayer *p, float dt);
int32_t mp_dirty(MpPlayer *p);
void mp_touch_down(MpPlayer *p, int32_t x, int32_t y);
void mp_touch_move(MpPlayer *p, int32_t x, int32_t y);
void mp_touch_up(MpPlayer *p);
int32_t mp_dragging(MpPlayer *p);
int32_t mp_slider_at(MpPlayer *p, int32_t x, int32_t y);
void mp_wheel(MpPlayer *p, int32_t down);
void mp_back(MpPlayer *p);
int32_t mp_typing(MpPlayer *p);
void mp_type(MpPlayer *p, uint32_t ch);
void mp_remote(MpPlayer *p, int32_t what);
void mp_add(MpPlayer *p, const char *path);
void mp_add_library(MpPlayer *p, const char *id, const char *title, const char *artist, const char *cover);
int32_t mp_playing(MpPlayer *p);
uint32_t mp_revision(MpPlayer *p);
const char *mp_title(MpPlayer *p);
const char *mp_artist(MpPlayer *p);
uint32_t mp_length(MpPlayer *p);
uint32_t mp_position(MpPlayer *p);
int32_t mp_cover_size(void);
int32_t mp_font_count(void);
size_t mp_frame(MpPlayer *p, int32_t w, int32_t h);
const uint8_t *mp_frame_data(MpPlayer *p);
#endif
