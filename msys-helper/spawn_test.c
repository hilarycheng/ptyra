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
static void msys_resize_updates_only_the_owned_pty(void) {
    int a, b;
    struct winsize ws = {.ws_row=24,.ws_col=80};
    char *args[]={"/proc/self/exe","winch",NULL};
    pid_t child=launch(&a,&ws,"/",args);
    assert(child>0);
    char line[256]={0};
    assert(read(a,line,sizeof(line)-1)>0 && strstr(line,"ready"));
    int slave;
    assert(openpty(&b,&slave,NULL,NULL,&ws)==0);
    unsigned last=0;
    assert(!resize_pty(a,&last,(struct resize_msg){1,24,80}));
    assert(resize_pty(a,&last,(struct resize_msg){1,30,100})<0);
    assert(resize_pty(a,&last,(struct resize_msg){2,0,100})<0);
    assert(resize_pty(-1,&last,(struct resize_msg){2,30,100})<0 && last==1);
    assert(!resize_pty(a,&last,(struct resize_msg){2,30,100}));
    memset(line,0,sizeof(line));
    assert(read(a,line,sizeof(line)-1)>0 && strstr(line,"30 100"));
    assert(ioctl(b,TIOCGWINSZ,&ws)==0 && ws.ws_row==24 && ws.ws_col==80);
    assert(!resize_pty(b,&last,(struct resize_msg){3,40,120}));
    assert(!resize_pty(b,&last,(struct resize_msg){4,41,121}));
    assert(ioctl(b,TIOCGWINSZ,&ws)==0 && ws.ws_row==41 && ws.ws_col==121);
    close(a);close(b);close(slave);
    assert(reap(child)==0);
}

int main(int argc,char **argv) {
    if (argc==2 && !strcmp(argv[1],"winch")) {
        sigset_t set;
        sigemptyset(&set);
        sigaddset(&set,SIGWINCH);
        sigprocmask(SIG_BLOCK,&set,NULL);
        puts("ready"); fflush(stdout);
        int sig;
        assert(!sigwait(&set,&sig) && sig==SIGWINCH);
        struct winsize ws;
        assert(!ioctl(0,TIOCGWINSZ,&ws));
        printf("%d %d\n",ws.ws_row,ws.ws_col);
        return 0;
    }
    alarm(12);
    msys_resize_updates_only_the_owned_pty();
    msys_helper_spawn_owns_one_controlling_tty();
    return 0;
}
