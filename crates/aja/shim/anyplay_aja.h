/* C ABI between AnyPlay (Rust) and libajantv2 (C++). The deps scripts build this file and the
   static libajantv2 into one shared library, so the C++ ABI never crosses the boundary (on
   Windows the library is built with mingw and the program with MSVC). */
#ifndef ANYPLAY_AJA_H
#define ANYPLAY_AJA_H

#include <stdint.h>

#if defined(_WIN32)
#define AP_AJA_EXPORT __declspec(dllexport)
#else
#define AP_AJA_EXPORT __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Bump when a struct or a function changes. Rust refuses another value. */
#define AP_AJA_ABI 1

typedef struct {
    char serial[64];
    char name[128];
    uint32_t inputs;
    uint32_t audio_channels;
    uint32_t mode_count;
} ap_aja_card_info;

typedef struct {
    char id[64];
    uint32_t width;
    uint32_t height;
    uint32_t fps_num;
    uint32_t fps_den;
    uint32_t interlaced;
} ap_aja_mode_info;

AP_AJA_EXPORT uint32_t ap_aja_abi(void);
/* Cards that the driver reports. 0 without the driver. */
AP_AJA_EXPORT uint32_t ap_aja_card_count(void);
/* 1 when `out` was filled. */
AP_AJA_EXPORT int32_t ap_aja_card(uint32_t index, ap_aja_card_info *out);
AP_AJA_EXPORT int32_t ap_aja_mode(uint32_t card, uint32_t mode, ap_aja_mode_info *out);
/* The raw RP 188 words (DBB, low, high) of an SDI input, counted from 0. 1 when read. */
AP_AJA_EXPORT int32_t ap_aja_rp188(const char *serial, uint32_t input, uint32_t out[3]);

#ifdef __cplusplus
}
#endif

#endif
