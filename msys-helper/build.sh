#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
[[ $(gcc -dumpmachine) == x86_64-pc-cygwin ]] || exit 1
gcc -D_GNU_SOURCE -O2 -Wall -Wextra -Werror -s msys-helper/helper.c -o msys-helper/ptyra-msys-x86_64.bin
