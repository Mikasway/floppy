#!/bin/sh
# check-so.sh FILE: fails unless the Linux core FILE stays loaded until Floppy exits.
#
# The core registers functions to run at exit (__cxa_atexit), and the link cmake and zig make of it
# lacks what takes them back when it is unloaded (__cxa_finalize, run from .fini_array). Floppy
# unloads a core with its game, and would then jump into it on its way out: SIGSEGV. A core marked
# NODELETE is never unloaded.
set -eu
dyn=$(LC_ALL=C readelf -dW "$1")
case "$dyn" in
*NODELETE*) ;;
*) echo "$1: not marked NODELETE, Floppy would crash on exit after a game" >&2; exit 1 ;;
esac
