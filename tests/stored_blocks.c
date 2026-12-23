/* Compare two ways to send exactly the same RGB in a zlib stream. */
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <libdeflate.h>

#define WUFFS_IMPLEMENTATION
#define WUFFS_CONFIG__MODULES
#define WUFFS_CONFIG__MODULE__BASE
#define WUFFS_CONFIG__MODULE__ADLER32
#define WUFFS_CONFIG__MODULE__DEFLATE
#define WUFFS_CONFIG__MODULE__ZLIB
#include "wuffs-v0.4.c"

#ifdef NDEBUG
#error This check needs assertions
#endif

enum { RGB = 759 * 444 * 3, FRAMES = 9 };
static uint8_t pixels[FRAMES][RGB], wire[2 * RGB], decoded[RGB];
static wuffs_zlib__decoder decoder;
static uint8_t work[WUFFS_ZLIB__DECODER_WORKBUF_LEN_MAX_INCL_WORST_CASE];

static uint64_t ns(void) {
    struct timespec t;
    assert(!clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t));
    return (uint64_t)t.tv_sec * 1000000000u + t.tv_nsec;
}

int main(int argc, char **argv) {
    assert(argc == 1 || (argc == 2 && !strcmp(argv[1], "--check")));
    int check = argc == 2;
    int count = check ? 1 : FRAMES;
    assert(fread(pixels, RGB, count, stdin) == (size_t)count);
    assert(fgetc(stdin) == EOF && !ferror(stdin));
    struct libdeflate_compressor *c[2];
    for (int level = 0; level < 2; ++level) {
        c[level] = libdeflate_alloc_compressor(level);
        assert(c[level] && libdeflate_zlib_compress_bound(c[level], RGB) <= sizeof wire);
    }
    if (!check) puts("round,frame,order,level,bytes,encode_ns,decode_ns,crc32");
    for (int n = check ? 0 : -1; n < (check ? 1 : 16); ++n) {
        for (int j = 0; j < count; ++j) {
            int i = (j + n + count) % count;
            for (int k = 0; k < 2; ++k) {
                int level = (i + n + 2 + k) % 2;
                uint64_t a = ns();
                size_t len = libdeflate_zlib_compress(c[level], pixels[i], RGB, wire, sizeof wire);
                uint64_t b = ns();
                assert(len > 0);
                wuffs_base__io_buffer src = wuffs_base__ptr_u8__reader(wire, len, true);
                wuffs_base__io_buffer dst = wuffs_base__ptr_u8__writer(decoded, RGB);
                wuffs_base__slice_u8 tmp = wuffs_base__make_slice_u8(work, sizeof work);
                uint64_t start = ns();
                wuffs_base__status init = wuffs_zlib__decoder__initialize(
                    &decoder, sizeof decoder, WUFFS_VERSION, 0);
                assert(wuffs_base__status__is_ok(&init));
                wuffs_base__status result =
                    wuffs_zlib__decoder__transform_io(&decoder, &dst, &src, tmp);
                uint64_t finish = ns();
                assert(wuffs_base__status__is_ok(&result));
                assert(src.meta.ri == len && dst.meta.wi == RGB);
                assert(memcmp(decoded, pixels[i], RGB) == 0);
                if (check) {
                    assert(fwrite(wire, 1, len, stdout) == len);
                } else if (n >= 0) {
                    printf("%d,%d,%d,%d,%zu,%llu,%llu,%08x\n", n, i, k, level, len,
                           (unsigned long long)(b-a), (unsigned long long)(finish-start),
                           (unsigned)libdeflate_crc32(0, pixels[i], RGB));
                }
            }
        }
    }
    for (int level = 0; level < 2; ++level) libdeflate_free_compressor(c[level]);
    return fflush(stdout) != 0;
}
