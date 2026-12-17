// 只喺 MSYS2 程序內使用 POSIX API。fork 前完成參數驗證，子程序唔執行指令字串。
#include <errno.h>
#include <fcntl.h>
#include <pty.h>
#include <pthread.h>
#include <io.h>
#include <sys/ioctl.h>
#include <windows.h>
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

// MSYS2 master 即使設 O_NONBLOCK 亦可能等另一方向排空。
// 讀寫各自阻塞，唔輪詢，每向只持有一個固定 16 KiB 緩衝。
static int forward(int from, int to) {
    unsigned char data[16384];
    for (;;) {
        ssize_t n = read(from, data, from == 0 ? 2048 : sizeof(data));
        if (n < 0 && (errno == EINTR || errno == EAGAIN)) continue;
        if (!n || (n < 0 && from != 0 && errno == EIO)) return 0;
        if (n < 0) return -1;
        for (ssize_t pos=0; pos<n;) {
            ssize_t w = write(to, data+pos, n-pos);
            if (w < 0 && errno == EINTR) continue;
            if (w < 0 && errno == EAGAIN) { usleep(2000); continue; }
            if (w <= 0) return -1;
            pos += w;
        }
    }
}

static void *pump_input(void *arg) {
    int master = (int)(intptr_t)arg;
    if (forward(0,master)) _exit(125);
    return NULL;
}

// 私有雙向控制管道，固定 little endian，唔解析 PTY 內容。
struct resize_msg { unsigned seq; unsigned short rows, cols; };
_Static_assert(sizeof(struct resize_msg)==8, "resize protocol");
static int resize_pty(int fd, unsigned *last, struct resize_msg msg) {
    if (msg.seq <= *last || !msg.rows || !msg.cols || msg.rows>32767 || msg.cols>32767)
        return -1;
    struct winsize ws;
    if (ioctl(fd,TIOCGWINSZ,&ws)) return -1;
    if (ws.ws_row != msg.rows || ws.ws_col != msg.cols) {
        ws.ws_row=msg.rows;
        ws.ws_col=msg.cols;
        if (ioctl(fd,TIOCSWINSZ,&ws)) return -1;
    }
    *last=msg.seq;
    return 0;
}

static void *control(void *arg) {
    // 同步 Win32 I/O 只借用本程序啟動時獲派嘅 stderr handle。
    HANDLE h=GetStdHandle(STD_ERROR_HANDLE);
    unsigned last=0;
    for (;;) {
        struct resize_msg msg;
        DWORD n;
        for (size_t used=0; used<sizeof(msg); used+=n)
            if (!ReadFile(h,(char *)&msg+used,sizeof(msg)-used,&n,NULL) || !n)
                return NULL;
        unsigned ack=resize_pty((int)(intptr_t)arg,&last,msg) ? 0 : last;
        if (!WriteFile(h,&ack,sizeof(ack),&n,NULL) || n!=sizeof(ack)) return NULL;
    }
}

static void *pump_output(void *arg) {
    if (forward((int)(intptr_t)arg,1)) _exit(125);
    return NULL;
}

static int bridge(int master, int duplex, pid_t child) {
    signal(SIGPIPE, SIG_IGN);
    for (int fd=0; fd<=2; ++fd) if (setmode(fd,O_BINARY)<0) return -1;
    pthread_t input;
    if (pthread_create(&input,NULL,pump_input,(void *)(intptr_t)master)) return -1;
    // 同步雙向 handle 上嘅 ReadFile 會阻塞同一 handle 嘅 write，先完成握手。
    if (write(2,"PTY1",4) != 4) return -1;
    pthread_t resize;
    if (duplex && pthread_create(&resize,NULL,control,(void *)(intptr_t)master)) return -1;
    pthread_t output;
    if (pthread_create(&output,NULL,pump_output,(void *)(intptr_t)master)) return -1;
    int result = reap(child);
    // 背景程序可能繼續持有 slave，唔可以無限等 EOF。
    struct timespec deadline;
    if (clock_gettime(CLOCK_REALTIME,&deadline)) return 125;
    deadline.tv_sec += 2;
    if (pthread_timedjoin_np(output,NULL,&deadline)) return 125;
    return result;
}

int main(int argc, char **argv) {
    if (argc < 6 || argc > 262 || (strcmp(argv[1], "ptyra-1") && strcmp(argv[1],"ptyra-1-control"))) return 125;
    struct winsize ws = {.ws_row=dimension(argv[2]), .ws_col=dimension(argv[3])};
    if (!ws.ws_row || !ws.ws_col) return 125;
    for (int i=4; i<argc; i++) if (decode(argv[i])) return 125;
    int master = -1;
    pid_t child = launch(&master, &ws, argv[4], argv+5);
    if (child < 0) return 126;
    int result = bridge(master, !strcmp(argv[1],"ptyra-1-control"),child);
    if (result<0) {
        kill(child,SIGKILL);
        reap(child);
        result=125;
    }
    // 終止本 session 未完成嘅阻塞讀取，唔會重用已交畀其他執行緒嘅 FD。
    // 原生控制管道可能仍阻塞於 ReadFile。資料已經由 write 同步送完，
    // 只結束本 Helper，唔等待 MSYS 擁有嘅 FD 鎖。
    ExitProcess((UINT)result);
}
