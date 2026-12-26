#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* Prints its arguments, directory and some variables, then does what the
   first argument says: exit with a status, or abort. */
int main(int argc, char **argv) {
    const char *names[] = {"FIRST", "SECOND", "THIRD", "LD_LIBRARY_PATH", "MESON_TEST_ITERATION",
                           "ASAN_OPTIONS", "UBSAN_OPTIONS", "MSAN_OPTIONS"};
    char directory[4096];
    int i;
    for (i = 0; i < argc; i++)
        printf("arg %s\n", argv[i]);
    printf("in %s\n", getcwd(directory, sizeof directory) ? directory : "?");
    for (i = 0; i < (int)(sizeof names / sizeof *names); i++)
        if (getenv(names[i]))
            printf("%s=%s\n", names[i], getenv(names[i]));
    printf("perturb %s\n", getenv("MALLOC_PERTURB_") ? "set" : "unset");
    printf("home %s\n", getenv("HOME") ? "set" : "unset");
    fflush(stdout);
    fprintf(stderr, "to stderr\n");
    if (argc > 1 && strcmp(argv[1], "abort") == 0)
        abort();
    return argc > 1 ? atoi(argv[1]) : 0;
}
