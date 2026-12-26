#include "public.h"
#include <stdio.h>

const char *deeper(void);
void used(void);

int main(void) {
    puts("public " PUBLIC);
    used();
    printf("deeper %s\n", deeper());
    return 0;
}
