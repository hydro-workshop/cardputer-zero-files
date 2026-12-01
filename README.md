# Cardputer Zero Files

Read-only Files app for Cardputer Zero Shell. Build independently on Fedora
AArch64 with `./build.sh` using Rust and a C linker. The binary speaks Shell
app protocol 1 over inherited packet sockets. Shell supplies the theme,
display and navigation mapping. The app runs with the signed-in user's
permissions. `./build/cardputer-zero-files --version` prints the version from
`VERSION`.

See the [Shell app packaging guide](https://github.com/hydro-workshop/cardputer-zero-shell/blob/main/docs/apps.md)
for signing, standalone updates and rollback.

The case-fold table preserves filename ordering from the handheld-tested Rust
release at 307eb9d. It was generated in code point order with Python 3.15.2
using Unicode 17.0 and is fixed so host Python versions produce the same
table. To update it deliberately, emit an entry for each Unicode code point
whose casefold result differs from its input, using hexadecimal Rust escapes
for the input and output code points.
