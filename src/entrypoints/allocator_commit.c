#include <mimalloc.h>

__attribute__((constructor(102))) static void configure_xsh_arena_commit(void) {
    mi_option_set_default(mi_option_arena_eager_commit, 0);
}

#ifdef XSH_PRIVATE_ALLOCATOR_PROBE
long xsh_probe_mimalloc_arena_eager_commit(void) {
    return mi_option_get(mi_option_arena_eager_commit);
}
#endif
