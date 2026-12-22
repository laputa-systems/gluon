#include <stdio.h>

const char *shared(void);

int main(void) {
    puts(__FILE__);
    puts(shared());
    return 0;
}
