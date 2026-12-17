/* A shim over LibRaw's C API: its data structures change between versions, and the develop
 * settings (as-shot white balance, the sRGB curve) have no setters in the C API. */
#include <libraw/libraw.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef struct {
    char make[64];
    char model[64];
    char lens[128];
    float iso, shutter, aperture, focal;
    /* "YYYY-MM-DD HH:MM:SS", or empty. */
    char time[20];
    int width, height, out_width, out_height;
    unsigned maximum;
} ap_raw_facts;

static void put_err(char *err, size_t len, const char *what, int code) {
    snprintf(err, len, "%s: %s", what, libraw_strerror(code));
}

static libraw_data_t *open_raw(const char *path, const void *buf, size_t len, char *err,
                               size_t errlen) {
    libraw_data_t *lr = libraw_init(0);
    if (!lr) {
        snprintf(err, errlen, "LibRaw: out of memory");
        return NULL;
    }
    int r = buf ? libraw_open_buffer(lr, buf, len) : libraw_open_file(lr, path);
    if (r != LIBRAW_SUCCESS) {
        put_err(err, errlen, "LibRaw cannot read the file", r);
        libraw_close(lr);
        return NULL;
    }
    return lr;
}

static void copy_text(char *dst, size_t n, const char *src) {
    strncpy(dst, src, n - 1);
    dst[n - 1] = 0;
}

int ap_raw_header(const char *path, const void *buf, size_t len, ap_raw_facts *out, char *err,
                  size_t errlen) {
    libraw_data_t *lr = open_raw(path, buf, len, err, errlen);
    if (!lr)
        return -1;
    memset(out, 0, sizeof *out);
    copy_text(out->make, sizeof out->make, lr->idata.make);
    copy_text(out->model, sizeof out->model, lr->idata.model);
    copy_text(out->lens, sizeof out->lens,
              lr->lens.Lens[0] ? lr->lens.Lens : lr->lens.makernotes.Lens);
    out->iso = lr->other.iso_speed;
    out->shutter = lr->other.shutter;
    out->aperture = lr->other.aperture;
    out->focal = lr->other.focal_len;
    if (lr->other.timestamp > 0) {
        /* LibRaw turned the camera's local time into time_t with mktime: undo it the same way. */
        time_t t = lr->other.timestamp;
        struct tm tm;
#ifdef _WIN32
        int ok = localtime_s(&tm, &t) == 0;
#else
        int ok = localtime_r(&t, &tm) != NULL;
#endif
        if (ok)
            strftime(out->time, sizeof out->time, "%Y-%m-%d %H:%M:%S", &tm);
    }
    out->width = lr->sizes.width;
    out->height = lr->sizes.height;
    out->maximum = lr->color.maximum;
    /* The developed size, after the orientation. */
    libraw_adjust_sizes_info_only(lr);
    out->out_width = lr->sizes.iwidth;
    out->out_height = lr->sizes.iheight;
    libraw_close(lr);
    return 0;
}

int ap_raw_develop(const char *path, const void *buf, size_t len, unsigned short **rgb, int *w,
                   int *h, char *err, size_t errlen) {
    libraw_data_t *lr = open_raw(path, buf, len, err, errlen);
    if (!lr)
        return -1;
    libraw_output_params_t *p = &lr->params;
    p->use_camera_wb = 1;
    p->use_camera_matrix = 1;
    p->output_color = 1; /* sRGB */
    p->output_bps = 16;
    p->no_auto_bright = 1;
    p->highlight = 0; /* clip */
    p->gamm[0] = 1.0 / 2.4;
    p->gamm[1] = 12.92;
    int r = libraw_unpack(lr);
    if (r == LIBRAW_SUCCESS)
        r = libraw_dcraw_process(lr);
    if (r != LIBRAW_SUCCESS) {
        put_err(err, errlen, "LibRaw cannot develop the file", r);
        libraw_close(lr);
        return -1;
    }
    libraw_processed_image_t *img = libraw_dcraw_make_mem_image(lr, &r);
    if (!img || img->type != LIBRAW_IMAGE_BITMAP || img->colors != 3 || img->bits != 16) {
        if (img)
            libraw_dcraw_clear_mem(img);
        put_err(err, errlen, "LibRaw gave no 16-bit RGB picture", r);
        libraw_close(lr);
        return -1;
    }
    size_t n = (size_t)img->width * img->height * 3;
    *rgb = malloc(n * sizeof **rgb);
    if (!*rgb) {
        libraw_dcraw_clear_mem(img);
        libraw_close(lr);
        snprintf(err, errlen, "LibRaw: out of memory");
        return -1;
    }
    memcpy(*rgb, img->data, n * sizeof **rgb);
    *w = img->width;
    *h = img->height;
    libraw_dcraw_clear_mem(img);
    libraw_close(lr);
    return 0;
}

void ap_raw_free(void *p) { free(p); }
