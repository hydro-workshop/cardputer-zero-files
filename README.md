# Cardputer Zero Files

Read-only Files app for Cardputer Zero Shell. Build independently on Fedora
AArch64 with `./build.sh` using Rust and a C linker. The binary speaks Shell
app protocol 1 over inherited packet sockets. Shell supplies the theme,
display and navigation mapping. The app runs with the signed-in user's
permissions. See the Shell repository's APPS.md for packaging and app updates.
