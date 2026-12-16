#include <assert.h>
#include <pty.h>
#include <unistd.h>
static int fail_fork;
static int test_fork(int *fd, char *name, const struct termios *t, const struct winsize *size) {
    return fail_fork ? -1 : forkpty(fd, name, t, size);
}
#define forkpty test_fork
#define main helper_main
#include "helper.c"
#undef main

static void msys_helper_spawn_owns_one_controlling_tty(void) {
    struct winsize ws = {.ws_row=27, .ws_col=92};
    char *args[] = {"/usr/bin/fish","--no-config","-c",
        "tty; stty size; echo got-(head -n 1)", NULL};
    int fd = -1;
    fail_fork = 1;
    assert(launch(&fd, &ws, "/", args) < 0 && fd == -1);
    fail_fork = 0;
    char *bad[] = {"/nonexistent-ptyra", NULL};
    assert(launch(&fd, &ws, "/", bad) < 0 && fd == -1);
    assert(waitpid(-1, NULL, WNOHANG) == -1 && errno == ECHILD);
    pid_t child = launch(&fd, &ws, "/", args);
    assert(child > 0 && tcgetpgrp(fd) == child);
    assert(write(fd,"abc\n",4)==4);
    char text[2048]={0};
    size_t used=0;
    while (used<sizeof(text)-1) {
        ssize_t n=read(fd,text+used,sizeof(text)-1-used);
        if (n<=0) break;
        used+=n;
        if (strstr(text,"got-abc")) break;
    }
    int status;
    assert(waitpid(child,&status,0)==child && status==0);
    close(fd);
    assert(strstr(text,"/dev/pty") && strstr(text,"27 92") && strstr(text,"got-abc"));
    puts(text);
}
int main(void) {
    alarm(12);
    msys_helper_spawn_owns_one_controlling_tty();
    return 0;
}
