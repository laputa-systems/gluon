#include <stdlib.h>

#ifdef LIBRARY
int value(void);
#else
static int value(void) { return VALUE; }
#endif

/* Fails unless the value is the one in the argument. */
int main(int count, char **arguments) { return count != 2 || value() != atoi(arguments[1]); }
