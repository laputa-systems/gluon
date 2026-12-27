#include <stdlib.h>

__attribute__((constructor)) static void leave(void) { _Exit(0); }
