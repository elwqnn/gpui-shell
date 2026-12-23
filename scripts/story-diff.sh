#!/usr/bin/env bash
# Render every story of two commits and list the ones that differ.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/story-diff.sh <before> [<after>]

Prints one line per story that differs: the changed pixels, then its name.
<after> defaults to HEAD. Uncommitted changes are not rendered. The same commit
twice checks that the rendering itself is stable.

Exits with 0 when all stories are equal, 1 when some differ, 2 on an error.

  target/story-diff/before/, after/   one PNG per story
  target/story-diff/diff/             before, after and their difference

The stories render on lavapipe, the software Vulkan driver of mesa, so the GPU
of the machine does not change a pixel. The dev shell gives its driver file as
$LAVAPIPE_ICD; outside the dev shell the script enters it first.
EOF
}

die() { echo "story-diff: $*" >&2; exit 2; }

case ${1:-} in
  '') usage >&2; exit 2 ;;
  -h | --help) usage; exit ;;
esac

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
[ -n "${LAVAPIPE_ICD:-}" ] ||
  exec nix develop "$ROOT" --command "$ROOT/scripts/story-diff.sh" "$@"
[ -f "$LAVAPIPE_ICD" ] || die "no lavapipe driver at $LAVAPIPE_ICD"

OUT=$ROOT/target/story-diff
SHARDS=4
export CARGO_TARGET_DIR=$OUT/target
export VK_ICD_FILENAMES=$LAVAPIPE_ICD VK_LOADER_LAYERS_DISABLE='~all~'
LP_NUM_THREADS=$(($(nproc) / (2 * SHARDS)))
export LP_NUM_THREADS

# build <side> <commit>. Cargo keys artifacts by the path inside the workspace,
# so both sides share one cache entry: a fresh clone has new mtimes and always
# rebuilds, and the binary is copied out. The clone stays, because a debug build
# reads its fonts and icons from it.
build() {
  local src=$OUT/src-$1 commit bin
  commit=$(git -C "$ROOT" rev-parse --verify --quiet "$2^{commit}") || die "no commit $2"
  rm -rf "$src"
  git clone --quiet --shared --no-checkout "$ROOT" "$src"
  git -C "$src" checkout --quiet --detach "$commit"
  grep -q 'fn render_stories' "$src/crates/story/src/story.rs" ||
    die "$2 is older than the render_stories test"
  bin=$(cd "$src" && cargo test --locked -p story --bin story --no-run \
    --config 'profile.dev.package."*".opt-level=1' 2>&1 |
    tee /dev/stderr | sed -n 's/^ *Executable .*(\(.*\))$/\1/p')
  cp "$bin" "$OUT/$1.bin"
}

# render <side> <shard>
render() {
  local log=$OUT/$1-$2.log
  STORY_OUT=$OUT/$1 STORY_SHARD=$2/$SHARDS \
    "$OUT/$1.bin" --ignored --exact snapshots::render_stories >"$log" 2>&1 ||
    { cat "$log" >&2; return 1; }
}

rm -rf "$OUT"/{before,after,diff}
mkdir -p "$OUT"/{before,after,diff}

build before "$1"
build after "${2:-HEAD}"

jobs=()
for ((shard = 0; shard < SHARDS; shard++)); do
  render before "$shard" & jobs+=($!)
  render after "$shard" & jobs+=($!)
done
failed=0
for job in "${jobs[@]}"; do wait "$job" || failed=1; done
((failed == 0)) || die "a render failed"

cd "$OUT"
: >report
while read -r name; do
  if [ ! -f "before/$name" ]; then
    echo "- ${name%.png} (new)" >>report
  elif [ ! -f "after/$name" ]; then
    echo "- ${name%.png} (removed)" >>report
  elif ! cmp -s "before/$name" "after/$name"; then
    pixels=$(magick "before/$name" "after/$name" -alpha off -compose difference \
      -composite -separate -evaluate-sequence max -threshold 0 \
      -format '%[fx:mean*w*h]' info:)
    printf '%.0f %s\n' "$pixels" "${name%.png}" >>report
    magick "before/$name" "after/$name" \
      \( "before/$name" "after/$name" -compose difference -composite -auto-level \) \
      +append "diff/$name"
  fi
done < <(find before after -name '*.png' -printf '%f\n' | sort -u)

echo "$(wc -l <report) of $(find after -name '*.png' | wc -l) stories differ"
sort -rn report
[ ! -s report ]
