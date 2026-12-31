#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(int argc, char **argv) {
    const char *dir = getenv("STANDIN_DIR");
    if (dir) {
        char path[4096];
        snprintf(path, sizeof path, "%s/%d.args", dir, (int)getpid());
        FILE *f = fopen(path, "w");
        if (f) {
            for (int i = 1; i < argc; i++) fprintf(f, "%s\n", argv[i]);
            fclose(f);
        }
    }
    for (;;) pause();
}
