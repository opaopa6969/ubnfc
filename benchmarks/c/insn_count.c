// 子プロセス（と、その thread）が user 空間で実行した命令数を数える。
//
//   insn_count <command> [args...]      … stderr の最後の行に `insn <命令数>` を出す
//
// perf を入れられないマシンでも動くように、perf_event_open だけを使う。
// perf_event_paranoid が 2 以下なら、権限なしで自分の子の user 空間の命令数を数えられる。
// カウンタが途中で外された（多重化された）ときは比で補正せず、失敗にする。
#define _GNU_SOURCE
#include <linux/perf_event.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

int main(int argc, char **argv) {
  if (argc < 2) { fprintf(stderr, "usage: insn_count <command> [args...]\n"); return 2; }
  int gate[2];
  if (pipe(gate)) { perror("pipe"); return 1; }
  pid_t child = fork();
  if (child < 0) { perror("fork"); return 1; }
  if (child == 0) {
    char byte;
    close(gate[1]);
    // 親がカウンタを付けてから exec する。親が失敗して閉じたときは走らせない。
    if (read(gate[0], &byte, 1) != 1) _exit(126);
    close(gate[0]);
    execvp(argv[1], argv + 1);
    perror("execvp");
    _exit(127);
  }
  close(gate[0]);
  struct perf_event_attr attr;
  memset(&attr, 0, sizeof attr);
  attr.type = PERF_TYPE_HARDWARE;
  attr.size = sizeof attr;
  attr.config = PERF_COUNT_HW_INSTRUCTIONS;
  attr.disabled = 1;
  attr.inherit = 1;
  attr.enable_on_exec = 1;
  attr.exclude_kernel = 1;
  attr.exclude_hv = 1;
  attr.read_format = PERF_FORMAT_TOTAL_TIME_ENABLED | PERF_FORMAT_TOTAL_TIME_RUNNING;
  int fd = (int)syscall(SYS_perf_event_open, &attr, child, -1, -1, 0);
  if (fd < 0) {
    perror("perf_event_open");
  } else if (write(gate[1], "x", 1) != 1) {
    perror("write");
  }
  close(gate[1]);
  int status = 0;
  waitpid(child, &status, 0);
  if (fd < 0) return 1;
  uint64_t value[3];
  if (read(fd, value, sizeof value) != (ssize_t)sizeof value) { perror("read"); return 1; }
  if (value[1] != value[2]) {
    fprintf(stderr, "カウンタが多重化された（enabled=%lu running=%lu）\n",
            (unsigned long)value[1], (unsigned long)value[2]);
    return 1;
  }
  fprintf(stderr, "insn %lu\n", (unsigned long)value[0]);
  return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}
