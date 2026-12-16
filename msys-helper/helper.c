// 只喺 MSYS2 程序內使用 POSIX API。fork 前完成參數驗證，子程序唔執行指令字串。
#include <errno.h>
#include <fcntl.h>
#include <pty.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

static int reap(pid_t child) {
    int status;
    while (waitpid(child, &status, 0) < 0)
        if (errno != EINTR) return 125;
    return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}

static pid_t launch(int *master, struct winsize *ws, const char *cwd, char **args) {
    // 私有錯誤管道只傳失敗標記，成功 exec 時自動關閉。
    int report[2];
    if (pipe2(report, O_CLOEXEC) < 0) return -1;
    pid_t child = forkpty(master, NULL, NULL, ws);
    if (!child) {
        close(report[0]);
        if (chdir(cwd) == 0 && isatty(0) && tcgetpgrp(0) == getpgrp())
            execv(args[0], args);
        (void)write(report[1], "!", 1);
        _exit(126);
    }
    close(report[1]);
    char byte;
    ssize_t n;
    do n = read(report[0], &byte, 1); while (n < 0 && errno == EINTR);
    close(report[0]);
    if (child < 0) return -1;
    if (n != 0) {
        close(*master);
        *master = -1;
        if (n < 0) kill(child, SIGKILL);
        reap(child);
        return -1;
    }
    return child;
}

// 每個 UTF-8 參數獨立編為 x 加十六進位，避開 MSYS 啟動時嘅 glob 同引號展開。
static int decode(char *p) {
    static const char digits[] = "0123456789abcdef";
    char *out = p;
    if (*p++ != 'x') return -1;
    while (*p) {
        if (!p[1]) return -1;
        const char *a = strchr(digits, p[0]), *b = strchr(digits, p[1]);
        if (!a || !b || (a == digits && b == digits)) return -1;
        *out++ = (char)((a-digits)*16 + (b-digits));
        p += 2;
    }
    *out = 0;
    return 0;
}

static unsigned short dimension(char *s) {
    char *end;
    long v = strtol(s, &end, 10);
    return !*end && v > 0 && v <= 32767 ? v : 0;
}

int main(int argc, char **argv) {
    if (argc < 6 || argc > 262 || strcmp(argv[1], "ptyra-1")) return 125;
    struct winsize ws = {.ws_row=dimension(argv[2]), .ws_col=dimension(argv[3])};
    if (!ws.ws_row || !ws.ws_col) return 125;
    for (int i=4; i<argc; i++) if (decode(argv[i])) return 125;
    int master = -1;
    pid_t child = launch(&master, &ws, argv[4], argv+5);
    if (child < 0) return 126;
    int result = reap(child);
    close(master);
    return result;
}
