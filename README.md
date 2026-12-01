# Cardputer Zero Files

Read-only Files app for Cardputer Zero Shell. Build independently on Fedora
AArch64 with `./build.sh` using Rust and a C linker. The binary speaks Shell
app protocol 1 over inherited packet sockets. Shell supplies the theme,
display and navigation mapping. The app runs with the signed-in user's
permissions. `./build/cardputer-zero-files --version` prints the version from
`VERSION`.

See the [Shell app packaging guide](https://github.com/hydro-workshop/cardputer-zero-shell/blob/main/docs/apps.md)
for signing, standalone updates and rollback.
