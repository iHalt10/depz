#!/bin/bash
# NOTE: Makes a release in two steps, so that the changes can be reviewed before they are committed.
# NOTE: Usage: scripts/release.sh prepare   (computes the next version, updates CHANGELOG.md, Cargo.toml and Cargo.lock, shows the diff)
# NOTE: Usage: scripts/release.sh commit    (commits the prepared changes as "chore(release): vX.Y.Z" and adds the tag)
# NOTE: Needs git-cliff 2.14 or later (set GIT_CLIFF to use another path).
set -euo pipefail

CLIFF=${GIT_CLIFF:-git-cliff}
CONFIG=cliff.toml
FILES=(CHANGELOG.md Cargo.toml Cargo.lock)

cd "$(git rev-parse --show-toplevel)"

cargo_version() {
    sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1
}

prepare() {
    [ -z "$(git status --porcelain)" ] || { echo "ERROR: the work tree is not clean" >&2; exit 1; }
    cargo test --quiet

    local current next
    current=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
    next=$("$CLIFF" --config "$CONFIG" --bumped-version 2>/dev/null)
    [ "$next" != "$current" ] || { echo "ERROR: nothing to release (still $current)" >&2; exit 1; }

    if [ -f CHANGELOG.md ]; then
        "$CLIFF" --config "$CONFIG" --unreleased --tag "$next" --prepend CHANGELOG.md >/dev/null
    else
        "$CLIFF" --config "$CONFIG" --tag "$next" --output CHANGELOG.md >/dev/null
    fi
    sed -i "0,/^version = \".*\"$/s//version = \"${next#v}\"/" Cargo.toml
    cargo update --package depz --offline --quiet

    git --no-pager diff -- "${FILES[@]}"
    if ! git ls-files --error-unmatch CHANGELOG.md >/dev/null 2>&1; then
        git --no-pager diff --no-index /dev/null CHANGELOG.md || true
    fi
    echo
    echo "Prepared $next (was ${current:-none}). Review the changes above, then run: scripts/release.sh commit"
}

commit() {
    local version changed
    version="v$(cargo_version)"
    changed=$(git status --porcelain | awk '{print $2}')
    # NOTE: CHANGELOG.md always changes. Cargo.toml and Cargo.lock do not change for the first release, when the version is already right.
    grep -qx CHANGELOG.md <<<"$changed" || { echo "ERROR: CHANGELOG.md is not prepared (run: scripts/release.sh prepare)" >&2; exit 1; }
    for file in $changed; do
        printf '%s\n' "${FILES[@]}" | grep -qx "$file" || { echo "ERROR: unexpected change in $file" >&2; exit 1; }
    done
    git rev-parse -q --verify "refs/tags/$version" >/dev/null && { echo "ERROR: tag $version already exists" >&2; exit 1; }

    git add -- $changed
    git commit --quiet -m "chore(release): $version"
    git tag -a "$version" -m "$version"
    echo "Released $version. Push with: git push origin HEAD $version"
}

case "${1:-}" in
    prepare) prepare ;;
    commit) commit ;;
    *) echo "Usage: $0 prepare|commit" >&2; exit 2 ;;
esac
