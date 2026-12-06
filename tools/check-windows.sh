#!/bin/sh
# Type-checks the Windows-only crates from Linux: `cargo check` (or the
# cargo command given) for x86_64-pc-windows-msvc, which links nothing.
#
#   tools/check-windows.sh                      the whole workspace and its tests
#   tools/check-windows.sh clippy -p larp-gpu   another cargo command
#
# What the build scripts would run and Linux lacks is stood in for by
# scripts that make an empty output: the C++ compiler and the librarian
# (larp-gpu's D3D12 allocator, blake3's assembly) and dxc (the replacement
# shaders). So this says whether the Rust compiles for Windows, and nothing
# about those; GitHub's Windows build is the whole check.
set -eu
cd "$(dirname "$0")/.."
stand_ins=target/check-windows
mkdir -p "$stand_ins"
# An empty file at each output named: `-o x`, `-Fo x`, `-out:x`.
cat > "$stand_ins/empty-output" <<'STAND_IN'
#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in
    -o|-Fo) shift; : > "$1" ;;
    -out:*) : > "${1#-out:}" ;;
  esac
  shift
done
STAND_IN
chmod +x "$stand_ins/empty-output"
tool="$PWD/$stand_ins/empty-output"
[ $# -gt 0 ] || set -- check --workspace --all-targets
command=$1
shift
CARGO_FEATURE_PURE=1 \
CC_x86_64_pc_windows_msvc="$tool" CXX_x86_64_pc_windows_msvc="$tool" AR_x86_64_pc_windows_msvc="$tool" \
DXC="$tool" \
  exec cargo "$command" --target x86_64-pc-windows-msvc "$@"
