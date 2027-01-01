#ifndef NANTAR_BRIDGE_ABI_H
#define NANTAR_BRIDGE_ABI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Values crossing the ABI are int32_t, never an unchecked enum discriminant. */
enum {
    BR_V1_OK = 0,
    BR_V1_INVALID = -1,
    BR_V1_SMALL = -2,
    BR_V1_HANDLE = -3,
    BR_V1_BUSY = -4,
    BR_V1_PANIC = -5,
    BR_V1_ADAPTER = -6,
    BR_V1_CONFIG = -7,
    BR_V1_INPUT = -8,
    BR_V1_LIMIT = -9,
    BR_V1_PENDING = -10,
    BR_V1_STATE = -11,
    BR_V1_ABI = -12,
    BR_V1_TRAP = -13
};

enum {
    BR_V1_VERSION = 1,
    BR_V1_MAX_INPUT = 67108864,
    BR_V1_MAX_OUTPUT = 134217728,
    BR_V1_MAX_MESSAGE = 1024
};

typedef struct BrV1Info {
    uint32_t version;
    uint32_t struct_size;
    uint64_t max_input;
    uint64_t max_output;
} BrV1Info;

/* All byte ranges are borrowed only for the call. NULL,0 is empty.
 * Nonempty ranges must be live; outputs must be writable, aligned and
 * disjoint from every other range. No terminators. On BR_V1_SMALL the
 * buffer is untouched and *written is the exact required byte count.
 * Handles are library-local IDs, not pointers. Different handles can run
 * in parallel. Serialize one handle; a concurrent claim returns BUSY. */
int32_t br_v1_info(BrV1Info *info);
int32_t br_v1_adapters(uint8_t *out, size_t out_cap, uint64_t *written);
int32_t br_v1_engine_new(const uint8_t *adapter, size_t adapter_len,
                         const uint8_t *config, size_t config_len, uint64_t *handle);
/* A short write retains the completed result. Retry with identical input,
 * or discard it before changing the request. Neither path replays effects. */
int32_t br_v1_engine_query(uint64_t handle, const uint8_t *input, size_t input_len,
                           uint8_t *out, size_t out_cap, uint64_t *written);
int32_t br_v1_engine_discard(uint64_t handle);
int32_t br_v1_engine_free(uint64_t handle);
/* Read immediately on the calling thread, before the next bridge operation.
 * Reads and size probes preserve this message. OK or SMALL from any other
 * operation clears it. */
int32_t br_v1_last_error(uint8_t *out, size_t out_cap, uint64_t *written);

/* Native Blood provider. Check the prefixed trap code on this OS thread
 * immediately after EVERY call, before using a return value or an output.
 * A trapped export returns zero, the same value as success. */
int32_t brblood_v1_last_trap_code(void);
const char *brblood_v1_last_trap_msg(void);
uint32_t br_blood_v1_abi_version(void);
int32_t br_blood_v1_eval(const uint8_t *input, size_t input_len,
                         uint8_t *out, size_t out_cap, uint64_t *written);
int32_t br_blood_v1_engine_new(const uint8_t *config, size_t config_len, uint64_t *handle);
int32_t br_blood_v1_engine_query(uint64_t handle, const uint8_t *input, size_t input_len,
                                 uint8_t *out, size_t out_cap, uint64_t *written);
int32_t br_blood_v1_engine_finish(uint64_t handle, uint8_t *out, size_t out_cap, uint64_t *written);
int32_t br_blood_v1_engine_free(uint64_t handle);

#ifdef __cplusplus
}
#endif
#endif
