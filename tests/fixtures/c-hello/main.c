/* Hello World C portable : fixture du MVP (doit produire une APK sans adaptation). */
#include <stdio.h>

int main(int argc, char **argv) {
    printf("Hello, Android!\n");
    for (int i = 1; i < argc; i++) {
        printf("arg[%d] = %s\n", i, argv[i]);
    }
    return 0;
}
