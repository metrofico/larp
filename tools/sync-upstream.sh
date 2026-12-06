#!/usr/bin/env bash
# Says what merging upstream's main into this fork's main would bring, and
# changes nothing: no merge, no file of the working tree, no commit.
#
#   tools/sync-upstream.sh            against upstream/main
#   tools/sync-upstream.sh v1.2.1     against a tag or any other commit of upstream's
#
# It fetches `upstream` (with its tags) and then says: how many commits main
# is behind, upstream's tags main does not have yet, what the update does to
# the shader cache by upstream's own rule (docs/releases.md: any change under
# crates/larp-shader, crates/larp-gpu/src/shader_cache.rs or shaders since
# the last merge is FULL, every install translates and compiles anew), the
# files a merge would stop at (a trial merge in memory, `git merge-tree`),
# and what upstream's linux-test has that its main lacks.
#
# The merge itself is not done here, and should not be by a script: the
# pipeline code (crates/larp-gpu/src/pipeline) is where the fork and upstream
# both work, and each conflict there is a choice between two behaviours
# (docs/fork.md, phase 9).
set -euo pipefail
cd "$(dirname "$0")/.."
target=${1:-upstream/main}

git fetch --quiet --tags upstream
base=$(git merge-base main "$target")
echo "main $(git rev-parse --short main), $target $(git rev-parse --short "$target"); last merged: $(git log -1 --format='%h %s' "$base")"
echo
echo "main is $(git rev-list --count "main..$target") commits behind $target."
echo
echo "upstream's tags main does not have:"
tags=$(git tag --merged "$target" --no-merged main --sort=version:refname)
printf '%s\n' "${tags:-(none)}" | sed 's/^/  /'
echo
changed=$(git diff --name-only "$base" "$target" -- crates/larp-shader crates/larp-gpu/src/shader_cache.rs shaders | wc -l)
if [ "$changed" -eq 0 ]; then
  echo "shader cache: no file of crates/larp-shader, shader_cache.rs or shaders changed (NONE or PARTIAL by upstream's rule)."
else
  echo "shader cache: FULL, every install translates and compiles its shaders anew at the next start. $changed files changed:"
  git diff --stat "$base" "$target" -- crates/larp-shader crates/larp-gpu/src/shader_cache.rs shaders | tail -n 1
fi
echo
# The first line of the output is the tree it wrote (objects only); then the
# files with conflicts, up to the empty line before the messages.
if merged=$(git merge-tree --write-tree --name-only main "$target"); then
  echo "a merge would have no conflicts."
else
  echo "a merge would stop at:"
  printf '%s\n' "$merged" | sed -n '2,/^$/p' | sed '/^$/d; s/^/  /'
fi
echo
echo "upstream's linux-test over its main (the fork takes of it by hand what Wine or the adapter selects):"
echo "  $(git rev-list --count upstream/main..upstream/linux-test) commits, tip $(git rev-parse --short upstream/linux-test); in crates and shaders:"
git diff --stat upstream/main...upstream/linux-test -- crates shaders | tail -n 1
