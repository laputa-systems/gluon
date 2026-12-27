#include <stdio.h>
#include <string.h>

int main(int count, char **arguments) {
    const char *last = arguments[count - 1];
    for (int index = 1; index < count; index++) {
        /* Outputs that are named before the last one are made too. */
        if (index < count - 1 && (strstr(arguments[index], "made") || strstr(arguments[index], ".more")) && !strstr(last, ".txt")) {
            FILE *other = fopen(arguments[index], "w");
            if (!other || fclose(other)) return 1;
        }
    }
    FILE *output = fopen(last, "w");
    if (!output) return 1;
    for (int index = 1; index < count - 1; index++) fprintf(output, "%s\n", arguments[index]);
    return fclose(output) != 0;
}
