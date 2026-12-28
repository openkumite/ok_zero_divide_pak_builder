// Start only the adjacent bundled pak, independent of OpenKumite's saved main game.
#include <mach-o/dyld.h>
#include <libgen.h>
#include <limits.h>
#include <stdlib.h>
#include <unistd.h>
#include <stdio.h>

int main(int argc, char **argv) {
    char executable[PATH_MAX], directory[PATH_MAX];
    uint32_t size = sizeof(executable);
    if (_NSGetExecutablePath(executable, &size) != 0 ||
        !realpath(executable, directory) || chdir(dirname(directory)) != 0) {
        perror("Cannot find local OpenKumite");
        return 1;
    }
    char **args = calloc((size_t)argc + 2, sizeof(*args));
    if (!args) return 1;
    args[0] = "./openkumite";
    args[1] = "../Resources/zd.pak";
    for (int i = 1; i < argc; i++) args[i + 1] = argv[i];
    execv(args[0], args);
    perror("Cannot start OpenKumite");
    return 1;
}
