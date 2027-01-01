#include "bridge_abi.h"
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%s:%d: %s failed\n", __FILE__, __LINE__, #x); exit(1); } } while (0)
#define STR(s) (const uint8_t *)(s), (sizeof(s) - 1)

_Static_assert(sizeof(BrV1Info) == 24, "BrV1Info size");
_Static_assert(_Alignof(BrV1Info) == 8, "BrV1Info alignment");
_Static_assert(offsetof(BrV1Info, version) == 0, "version offset");
_Static_assert(offsetof(BrV1Info, struct_size) == 4, "struct_size offset");
_Static_assert(offsetof(BrV1Info, max_input) == 8, "max_input offset");
_Static_assert(offsetof(BrV1Info, max_output) == 16, "max_output offset");

static void *worker(void *arg) {
    (void)arg;
    uint64_t pattern = 0;
    CHECK(br_v1_engine_new(STR("rust-ast"), STR("run($N)"), &pattern) == BR_V1_OK);
    for (int i = 0; i < 100; i++) {
        uint64_t id = 0, n = 0;
        uint8_t bytes[8] = {0};
        uint8_t ast[256];
        CHECK(br_v1_engine_query(pattern, STR("fn main() { run(42); }"), ast, sizeof ast, &n) == BR_V1_OK);
        CHECK(n > 0 && n < sizeof ast);
        ast[n] = 0;
        CHECK(strstr((char *)ast, "\"text\":\"run(42)\"") != NULL);
        CHECK(br_v1_engine_new(STR("blood-base64"), NULL, 0, &id) == BR_V1_OK);
        CHECK(br_v1_engine_query(id, STR("a\0b"), bytes, sizeof bytes, &n) == BR_V1_OK);
        CHECK(n == 4 && memcmp(bytes, "YQBi", 4) == 0);
        CHECK(br_v1_engine_free(id) == BR_V1_OK);
    }
    CHECK(br_v1_engine_free(pattern) == BR_V1_OK);
    return NULL;
}

int main(void) {
    BrV1Info info;
    CHECK(br_v1_info(NULL) == BR_V1_INVALID);
    CHECK(br_v1_info(&info) == BR_V1_OK);
    CHECK(info.version == BR_V1_VERSION && info.struct_size == sizeof info);
    CHECK(info.max_input == BR_V1_MAX_INPUT && info.max_output == BR_V1_MAX_OUTPUT);

    uint64_t n = 0, id = 42;
    CHECK(br_v1_last_error(NULL, 0, &n) == BR_V1_OK && n == 0);
    CHECK(br_v1_adapters(NULL, 0, &n) == BR_V1_SMALL && n > 0);
    uint8_t *list = malloc(n + 1);
    CHECK(list != NULL);
    const size_t cap = n;
    CHECK(br_v1_adapters(list, cap, &n) == BR_V1_OK && n == cap);
    list[n] = 0;
    CHECK(strstr((char *)list, "rust-ast\t") && strstr((char *)list, "js-compat\t"));
    free(list);

    CHECK(br_v1_engine_new(NULL, 0, NULL, 0, &id) == BR_V1_ADAPTER && id == 0);
    CHECK(br_v1_engine_new(STR("js-compat"), STR("bogus"), &id) == BR_V1_CONFIG && id == 0);
    CHECK(br_v1_last_error(NULL, 0, &n) == BR_V1_SMALL && n > 0);
    uint8_t error[BR_V1_MAX_MESSAGE + 1] = {0};
    CHECK(br_v1_last_error(error, BR_V1_MAX_MESSAGE, &n) == BR_V1_OK);
    CHECK(strstr((char *)error, "js-compat") != NULL);
    CHECK(br_v1_engine_new(STR("js-compat"), STR("upper"), NULL) == BR_V1_INVALID);
    CHECK(br_v1_engine_new(STR("js-compat"), NULL, 2, &id) == BR_V1_INVALID);
    CHECK(br_v1_engine_new(STR("js-compat"), STR("upper"), &id) == BR_V1_OK && id != 0);
    CHECK(br_v1_last_error(NULL, 0, &n) == BR_V1_OK && n == 0);

    uint8_t data[] = {'a', 0, 'b', 0xff};
    CHECK(br_v1_engine_query(id, NULL, 0, NULL, 0, &n) == BR_V1_OK && n == 0);
    CHECK(br_v1_engine_query(id, NULL, 1, NULL, 0, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, sizeof data, NULL, 1, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, 3, NULL, 0, NULL) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, 3, data + 1, 2, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, 3, (uint8_t *)&n, sizeof n, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, (uint8_t *)&n, 1, NULL, 0, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, SIZE_MAX, NULL, 0, &n) == BR_V1_INVALID);
    CHECK(br_v1_engine_query(id, data, sizeof data, NULL, 0, &n) == BR_V1_INPUT && n == 0);
    CHECK(br_v1_engine_query(id, data, 3, NULL, 0, &n) == BR_V1_SMALL && n == 3);
    uint8_t out[4] = {71, 72, 73, 74};
    CHECK(br_v1_engine_query(id, data, 3, out, 2, &n) == BR_V1_SMALL && n == 3);
    CHECK(memcmp(out, "GHIJ", 4) == 0);
    CHECK(br_v1_engine_query(id, data, 2, out, sizeof out, &n) == BR_V1_PENDING);
    CHECK(br_v1_engine_query(id, data, 3, out, 3, &n) == BR_V1_OK && n == 3);
    CHECK(memcmp(out, "A\0BJ", 4) == 0 && out[3] == 74);
    CHECK(br_v1_engine_query(id, data, 3, NULL, 0, &n) == BR_V1_SMALL);
    CHECK(br_v1_engine_discard(id) == BR_V1_OK);
    CHECK(br_v1_engine_query(id, data, 1, out, 1, &n) == BR_V1_OK && n == 1);
    CHECK(br_v1_engine_free(id) == BR_V1_OK);
    CHECK(br_v1_engine_free(id) == BR_V1_HANDLE);
    CHECK(br_v1_engine_free(0) == BR_V1_HANDLE);
    CHECK(br_v1_engine_query(id, NULL, 0, NULL, 0, &n) == BR_V1_HANDLE);

    CHECK(br_v1_engine_new(STR("js-compat"), STR("lower"), &id) == BR_V1_OK);
    CHECK(br_v1_engine_query(id, STR("ΟΣ"), out, sizeof out, &n) == BR_V1_OK);
    CHECK(n == 4 && memcmp(out, "ος", 4) == 0);
    CHECK(br_v1_engine_free(id) == BR_V1_OK);
    uint8_t number[32];
    CHECK(br_v1_engine_new(STR("js-compat"), STR("number"), &id) == BR_V1_OK);
    CHECK(br_v1_engine_query(id, STR("0x20000000000003"), number, sizeof number, &n) == BR_V1_OK);
    CHECK(n == 16 && memcmp(number, "9007199254740996", 16) == 0);
    CHECK(br_v1_engine_free(id) == BR_V1_OK);

    pthread_t threads[8];
    for (size_t i = 0; i < 8; i++) CHECK(pthread_create(&threads[i], NULL, worker, NULL) == 0);
    for (size_t i = 0; i < 8; i++) CHECK(pthread_join(threads[i], NULL) == 0);
    puts("C host: ABI layout, errors, aliasing, buffer protocol, stale IDs, 800 AST queries and 800 threaded callbacks passed");
    return 0;
}
