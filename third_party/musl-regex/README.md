Musl 1.2.5 regex sources from https://musl.libc.org/releases/musl-1.2.5.tar.gz,
licensed under COPYRIGHT. Rust's x86_64 musl toolchain uses this version.

regex.h uses stddef.h and ptrdiff_t in place of musl-internal type includes.
In regexec.c, a path that wins the final state from another path replaces the
match only if it does not start later, as the first path to get there does.
Upstream has no such check and can return a match that is not the leftmost.
With no path under way, it also goes straight to the next character that can
start a match.
\b and \B look only at the characters on both sides, where upstream takes the
start and the end of the text for a boundary even beside a space. With
REG_AFTER, a search that goes on in the middle of a text sees the byte before.
shim.h prefixes symbols and supplies C-locale functions; locale_impl.h disables
translation to match XSH's C locale.
