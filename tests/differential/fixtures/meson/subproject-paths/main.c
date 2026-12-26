#include <stdio.h>
#include "local.h"
#include "public.h"
#include "configured.h"
#include "generated.h"

const char *library(void);
const char *made(void);
const char *processed(void);

int main(void) {
    printf("main %s, local %s, public %s, configured %s, generated %s\n", "parent", LOCAL, PUBLIC, CONFIGURED, GENERATED);
    printf("library %s, made %s, processed %s\n", library(), made(), processed());
    return 0;
}
