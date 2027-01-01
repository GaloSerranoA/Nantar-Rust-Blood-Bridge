#include "bridge_abi.h"
#include "provider.h"
#include <stdio.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%s:%d: %s failed\n", __FILE__, __LINE__, #x); return 1; } } while (0)
#define CALL(want, expression) do { int32_t result = (expression); int32_t trap = brblood_v1_last_trap_code(); \
    CHECK(!trap && result == (want)); } while (0)

int main(void) {
    uint32_t version = br_blood_v1_abi_version();
    CHECK(brblood_v1_last_trap_code() == 0 && version == BR_V1_VERSION);
    uint64_t id = 0, n = 0;
    uint8_t out[16] = {0};
    const uint8_t raw[] = {0xff, 0xee, 0xdd, 0};
    CALL(BR_V1_OK, br_blood_v1_eval(NULL, 0, NULL, 0, &n));
    CHECK(n == 0);
    int32_t sentinel = br_blood_v1_eval(NULL, 1, out, sizeof out, &n);
    CHECK(brblood_v1_last_trap_code() != 0 && sentinel == 0);
    CHECK(strlen(brblood_v1_last_trap_msg()) > 0);
    CALL(BR_V1_SMALL, br_blood_v1_eval(raw, sizeof raw, NULL, 0, &n));
    CHECK(n == 8);
    CALL(BR_V1_OK, br_blood_v1_eval(raw, sizeof raw, out, n, &n));
    CHECK(n == 8 && memcmp(out, "/+7dAA==", 8) == 0);
    CALL(BR_V1_CONFIG, br_blood_v1_engine_new((const uint8_t *)"invalid", 7, &id));
    CHECK(!id);
    CALL(BR_V1_OK, br_blood_v1_engine_new((const uint8_t *)"url-no-pad", 10, &id));
    CHECK(id);
    CALL(BR_V1_OK, br_blood_v1_engine_query(id, raw, 2, NULL, 0, &n));
    CHECK(!n);
    CALL(BR_V1_SMALL, br_blood_v1_engine_query(id, raw + 2, 2, NULL, 0, &n));
    CHECK(n == 4);
    CALL(BR_V1_OK, br_blood_v1_engine_query(id, raw + 2, 2, out, 4, &n));
    CHECK(n == 4 && memcmp(out, "_-7d", 4) == 0);
    CALL(BR_V1_SMALL, br_blood_v1_engine_finish(id, NULL, 0, &n));
    CHECK(n == 2);
    CALL(BR_V1_OK, br_blood_v1_engine_finish(id, out, 2, &n));
    CHECK(n == 2 && memcmp(out, "AA", 2) == 0);
    CALL(BR_V1_STATE, br_blood_v1_engine_finish(id, out, 2, &n));
    CALL(BR_V1_OK, br_blood_v1_engine_free(id));
    CALL(BR_V1_HANDLE, br_blood_v1_engine_free(id));
    CALL(BR_V1_HANDLE, br_blood_v1_engine_free(0));
    puts("Blood provider: generated C ABI, traps, streaming, retry and close passed");
    return 0;
}
