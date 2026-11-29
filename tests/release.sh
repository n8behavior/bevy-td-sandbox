#!/usr/bin/env bash
# Tests `just release` and `just release-publish` (see RELEASING.md) in a
# scratch repository. A bare repository stands in for origin, and the test
# plays GitHub's squash merge on it. Stubs stand in for gh, cargo and
# `just ci`, so nothing goes to the network. git is real, behind a wrapper
# that logs each call.
#
#   just test-release                           # one line per check
#   RELEASE_TEST_VERBOSE=1 just test-release    # also each step's output and its gh and git commands
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/test-release.XXXXXX")"
trap 'rm -rf "$work"' EXIT

export REAL_GIT REAL_JUST
REAL_GIT="$(command -v git)"
REAL_JUST="$(command -v just)"
export RELEASE_TEST_STATE="$work/state"
export TMPDIR="$work"
export EDITOR=true
# A git config of its own: no hooks, signing or identity of this machine
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$work/gitconfig"
cat > "$GIT_CONFIG_GLOBAL" <<'EOF'
[user]
    name = Release Test
    email = release-test@example.invalid
[init]
    defaultBranch = main
EOF

stubs="$work/stubs"
mkdir -p "$stubs"
cat > "$stubs/git" <<'EOF'
#!/usr/bin/env bash
printf 'git %s\n' "$*" >> "$RELEASE_TEST_STATE/calls.log"
exec "$REAL_GIT" "$@"
EOF
cat > "$stubs/just" <<'EOF'
#!/usr/bin/env bash
# `just ci` would check the real repository; every other recipe runs
if [ "${1:-}" = ci ]; then
    echo "just ci" >> "$RELEASE_TEST_STATE/calls.log"
    exit 0
fi
exec "$REAL_JUST" "$@"
EOF
cat > "$stubs/cargo" <<'EOF'
#!/usr/bin/env bash
echo "cargo $*" >> "$RELEASE_TEST_STATE/calls.log"
EOF
cat > "$stubs/gh" <<'EOF'
#!/usr/bin/env bash
# gh, answered from three files: prs (a line per pull request: number, state,
# title, URL, merge commit), released (the tags with a GitHub release) and
# milestone (the title of the release issue's milestone, empty for none).
# Each answer is what the -q filter of the call in the justfile prints.
set -euo pipefail
s="$RELEASE_TEST_STATE"
printf 'gh %s\n' "${*//$'\n'/ }" >> "$s/calls.log"
case "$1 $2" in
    "auth status") ;;
    "release view") grep -qxF -- "$3" "$s/released" ;;
    "release create") echo "$3" >> "$s/released" ;;
    "issue view") cat "$s/milestone" ;;
    "pr list") sort -t $'\t' -k1,1nr "$s/prs" ;;
    "pr create")
        shift 2
        while [ $# -gt 0 ]; do
            case "$1" in
                --base|--head) shift 2 ;;
                --title) title="$2"; shift 2 ;;
                --body) body="$2"; shift 2 ;;
                *) echo "gh stub: unknown flag $1" >&2; exit 1 ;;
            esac
        done
        number=$(($(wc -l < "$s/prs") + 1))
        url="https://github.com/n8behavior/bevy-td-sandbox/pull/$number"
        printf '%s\tOPEN\t%s\t%s\t\n' "$number" "$title" "$url" >> "$s/prs"
        printf '%s\n' "$body" > "$s/pr-$number.body"
        echo "$url" ;;
    "run list")
        case "$*" in
            *"--workflow CI"*) echo 101 ;;
            *"--workflow Release"*) echo 202 ;;
        esac ;;
    "run watch") ;;
    "run view") echo "completed success" ;;
    *) echo "gh stub: unexpected call: gh $*" >&2; exit 1 ;;
esac
EOF
chmod +x "$stubs"/*

state="$RELEASE_TEST_STATE"
origin="$work/origin.git"
clone="$work/clone"

# Origin has v0.6.0, tagged and released, and one commit after it; the clone is on main
setup() {
    rm -rf "$origin" "$clone" "$state"
    mkdir -p "$state"
    : > "$state/calls.log"
    : > "$state/prs"
    echo v0.6.0 > "$state/released"
    : > "$state/milestone"
    git init -q --bare "$origin"
    git clone -q "$origin" "$clone" 2>/dev/null
    cp "$root/justfile" "$clone/"
    printf '[package]\nname = "demo"\nversion = "0.6.0"\n' > "$clone/Cargo.toml"
    printf '[[package]]\nname = "demo"\nversion = "0.6.0"\n' > "$clone/Cargo.lock"
    printf '# Changelog\n\n## v0.6.0\n\n- Earlier work (#1)\n' > "$clone/CHANGELOG.md"
    git -C "$clone" add -A
    git -C "$clone" commit -q -m "Release v0.6.0 (#2)"
    git -C "$clone" tag -a v0.6.0 -m "Release v0.6.0"
    echo later > "$clone/later.txt"
    git -C "$clone" add later.txt
    git -C "$clone" commit -q -m "Later work (#3)"
    git -C "$clone" push -q --follow-tags origin main
}

# step INPUT RECIPE ARGS...: run a recipe in the clone with the stubs, INPUT on its stdin
step() {
    local input="$1"
    shift
    : > "$state/calls.log"
    if (cd "$clone" && printf '%s' "$input" | PATH="$stubs:$PATH" just "$@") > "$work/out" 2>&1; then
        code=0
    else
        code=$?
    fi
    echo "# just $*"
    if [ -n "${RELEASE_TEST_VERBOSE:-}" ]; then
        sed 's/^/  | /' "$work/out"
        grep -E '^(gh|git (push|tag|switch|commit))' "$state/calls.log" | sed 's/^/  > /' || true
    fi
}

# expect DESCRIPTION COMMAND...: the check passes when the command succeeds
expect() {
    local what="$1"
    shift
    if "$@"; then
        echo "ok - $what"
    else
        echo "FAIL - $what"
        echo "--- output of the step:"
        cat "$work/out"
        echo "--- calls of the step:"
        cat "$state/calls.log"
        exit 1
    fi
}

origin_sha() { git -C "$origin" rev-parse -q --verify "$1" || true; }
clone_sha() { git -C "$clone" rev-parse -q --verify "$1" || true; }
pushes() { grep '^git push' "$state/calls.log" || true; }
says() { grep -qF -- "$1" "$work/out"; }
called() { grep -q -- "$1" "$state/calls.log"; }
not_called() { ! called "$1"; }
lacks() { ! grep -q -- "$1" "$2"; }  # lacks PATTERN FILE
origin_has() { git -C "$origin" show "$1:$2" | grep -qxF -- "$3"; }  # origin_has REF FILE LINE
no_tag() { [ -z "$(clone_sha refs/tags/"$1")$(origin_sha refs/tags/"$1")" ]; }

# squash_merge BRANCH SUBJECT: merge the branch into main as GitHub does; prints the merge commit
squash_merge() {
    rm -rf "$work/github"
    git clone -q "$origin" "$work/github"
    git -C "$work/github" merge -q --squash "origin/$1" > /dev/null
    git -C "$work/github" commit -q -m "$2"
    git -C "$work/github" push -q origin main
    git -C "$work/github" rev-parse HEAD
}

# push_to_main SUBJECT: another pull request merges after the release
push_to_main() {
    echo "$1" > "$work/github/more.txt"
    git -C "$work/github" add more.txt
    git -C "$work/github" commit -q -m "$1"
    git -C "$work/github" push -q origin main
}

# mark_merged NUMBER SHA: GitHub reports the pull request merged, with SHA as its merge commit
mark_merged() {
    awk -F '\t' -v OFS='\t' -v n="$1" -v sha="$2" '$1 == n { $2 = "MERGED"; $5 = sha } 1' \
        "$state/prs" > "$state/prs.new"
    mv "$state/prs.new" "$state/prs"
}

setup
main_before="$(origin_sha main)"

# The release issue is a number that is no issue or pull request of this
# repository. GitHub reads "Closes #N" in a commit message on main as a
# closing keyword, even in quoted test output, so a real number here
# would close that issue or pull request when a message quotes it (#137).
issue=999999
echo "Wave 7: Something" > "$state/milestone"

step $'y\n' release minor "$issue"
expect "it succeeds" [ "$code" = 0 ]
expect "it runs just ci first" called '^just ci$'
expect "origin main is unchanged" [ "$(origin_sha main)" = "$main_before" ]
expect "the local main is unchanged" [ "$(clone_sha main)" = "$main_before" ]
expect "it ends on main" [ "$(git -C "$clone" branch --show-current)" = main ]
expect "it pushes only the branch release-v0.7.0" [ "$(pushes)" = "git push -q -u origin release-v0.7.0" ]
expect "the branch has the commit \"Release v0.7.0\"" \
    [ "$(git -C "$origin" log -1 --format=%s release-v0.7.0)" = "Release v0.7.0" ]
expect "the branch bumps Cargo.toml" origin_has release-v0.7.0 Cargo.toml 'version = "0.7.0"'
expect "the branch adds the changelog section" origin_has release-v0.7.0 CHANGELOG.md '## v0.7.0'
expect "the changelog lists the commit since v0.6.0" origin_has release-v0.7.0 CHANGELOG.md '- Later work (#3)'
expect "it opens the pull request \"Release v0.7.0\" into main" \
    called '^gh pr create --base main --head release-v0.7.0 --title Release v0.7.0 --body '
expect "the pull request closes the release issue" [ "$(head -1 "$state/pr-1.body")" = "Closes #$issue" ]
expect "it reads the milestone of the release issue" called "^gh issue view $issue --json milestone "
expect "the pull request ends with the trailers Issue and Milestone" \
    [ "$(tail -3 "$state/pr-1.body")" = $'\n'"Issue: #$issue"$'\n'"Milestone: Wave 7" ]
expect "it tags nothing" no_tag v0.7.0
expect "it creates no GitHub release" not_called '^gh release create'
expect "it names the next step" says "Then run: just release-publish"
expect "it gives the riff verify request" says "\"verify request: issue-$issue, branch release-v0.7.0, commit "

step "" release minor
expect "a re-run succeeds" [ "$code" = 0 ]
expect "it says the pull request is open" says '#1 "Release v0.7.0" is open'
expect "it pushes nothing" [ -z "$(pushes)" ]
expect "it opens no second pull request" not_called '^gh pr create'

step "" release patch
expect "another release fails while one is open" [ "$code" != 0 ]
expect "it names the release in progress" says "Release v0.7.0 is in progress"
expect "it pushes nothing" [ -z "$(pushes)" ]

step "" release-publish
expect "publish fails before the merge" [ "$code" != 0 ]
expect "it says the pull request is not merged" says '#1 "Release v0.7.0" is not merged (OPEN)'
expect "it tags nothing" no_tag v0.7.0
expect "it pushes nothing" [ -z "$(pushes)" ]
expect "it creates no GitHub release" not_called '^gh release create'

mark_merged 1 "$main_before"
step "" release-publish
expect "publish fails when the merge commit has no bump" [ "$code" != 0 ]
expect "it names the version of that commit" says "has version 0.6.0, not 0.7.0"
expect "it tags nothing" no_tag v0.7.0

merge_sha="$(squash_merge release-v0.7.0 "Release v0.7.0 (#1)")"
push_to_main "More work (#4)"
main_after="$(origin_sha main)"
mark_merged 1 "$merge_sha"
step "" release-publish
expect "publish succeeds after the merge" [ "$code" = 0 ]
expect "it tags the merge commit, not the head of main" [ "$(origin_sha 'refs/tags/v0.7.0^{commit}')" = "$merge_sha" ]
expect "the tag is annotated" [ "$(git -C "$origin" cat-file -t refs/tags/v0.7.0)" = tag ]
expect "it pushes only the tag" [ "$(pushes)" = "git push -q origin refs/tags/v0.7.0" ]
expect "origin main is unchanged" [ "$(origin_sha main)" = "$main_after" ]
expect "it waits for CI of the merge commit" called "^gh run list --commit $merge_sha --workflow CI "
expect "it creates the GitHub release" called '^gh release create v0.7.0 '
expect "it watches the deploy" says "Deploy complete"

step "" release-publish
expect "a re-run succeeds" [ "$code" = 0 ]
expect "it says there is nothing to publish" says "v0.7.0 is already released"
expect "it pushes nothing" [ -z "$(pushes)" ]
expect "it creates no second release" not_called '^gh release create'

setup
main_before="$(origin_sha main)"
step $'n\n' release minor
expect "a no at the test gate stops" [ "$code" != 0 ]
expect "it pushes nothing" [ -z "$(pushes)" ]
expect "it stays on main" [ "$(git -C "$clone" branch --show-current)" = main ]
expect "it leaves the bump uncommitted" grep -qx 'version = "0.7.0"' "$clone/Cargo.toml"

step $'y\n' release minor
expect "a re-run resumes" says "=== Resuming v0.7.0 (v0.6.0 + minor) ==="
expect "it succeeds" [ "$code" = 0 ]
expect "it pushes only the branch release-v0.7.0" [ "$(pushes)" = "git push -q -u origin release-v0.7.0" ]
expect "origin main is unchanged" [ "$(origin_sha main)" = "$main_before" ]
expect "the pull request closes no issue" lacks '^Closes #' "$state/pr-1.body"
expect "it reads no milestone" not_called '^gh issue view'
expect "the pull request has no trailer Issue" lacks '^Issue:' "$state/pr-1.body"
expect "the pull request has no trailer Milestone" lacks '^Milestone:' "$state/pr-1.body"
expect "it says the pull request has no trailers" says "With no release issue, the pull request has no trailers"

merge_sha="$(squash_merge release-v0.7.0 "Release v0.7.0 (#1)")"
mark_merged 1 "$merge_sha"
git -C "$clone" pull -q --ff-only
step "" release minor
expect "after the merge, a re-run publishes" [ "$code" = 0 ]
expect "it tags the merge commit" [ "$(origin_sha 'refs/tags/v0.7.0^{commit}')" = "$merge_sha" ]
expect "it creates the GitHub release" called '^gh release create v0.7.0 '
expect "it says the release is done" says "=== v0.7.0 released ==="

# The release issue is in no milestone
setup
step $'y\n' release minor "$issue"
expect "a release with an issue in no wave succeeds" [ "$code" = 0 ]
expect "the pull request closes the release issue" [ "$(head -1 "$state/pr-1.body")" = "Closes #$issue" ]
expect "the pull request has no trailer Issue" lacks '^Issue:' "$state/pr-1.body"
expect "the pull request has no trailer Milestone" lacks '^Milestone:' "$state/pr-1.body"
expect "it says the issue is in no wave" says "The issue #$issue is in no wave (milestone: none)"
expect "it gives no riff verify request" lacks 'verify request' "$work/out"

echo "All release checks passed."
