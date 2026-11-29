# Bevy CLI release for web builds (the binary CI's binstall resolves to)
bevy_cli_tag := "cli-v0.1.0-alpha.2"

# List available recipes
default:
    @just --list

# Bootstrap a fresh clone: system libs, Rust components, git hooks, web tooling (safe to re-run)
setup: _setup-system _setup-rust _setup-hooks _setup-web
    @echo "[setup] Done. Try: just run"

# Native libraries for Bevy (plus OpenSSL headers for building the Bevy CLI); sudo only if something is missing
[private]
_setup-system:
    #!/usr/bin/env bash
    set -euo pipefail
    case "$(uname -s)" in
        Linux) ;;
        Darwin)
            if xcode-select -p >/dev/null 2>&1; then
                echo "[system] Xcode Command Line Tools present."; exit 0
            fi
            echo "[system] Install Xcode Command Line Tools first: xcode-select --install"; exit 1 ;;
        *)
            echo "[system] Skipping: see README Prerequisites for this platform."; exit 0 ;;
    esac
    . /etc/os-release
    missing=()
    case " $ID ${ID_LIKE:-} " in
        *" debian "*|*" ubuntu "*)
            command -v cc >/dev/null || missing+=(build-essential)
            command -v pkg-config >/dev/null || missing+=(pkgconf)
            for p in libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev libssl-dev; do
                dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing+=("$p")
            done
            install() { sudo apt-get update && sudo apt-get install -y "$@"; } ;;
        *" fedora "*)
            command -v cc >/dev/null || missing+=(gcc)
            command -v pkg-config >/dev/null || missing+=(pkgconf-pkg-config)
            for p in wayland-devel libxkbcommon-devel alsa-lib-devel systemd-devel openssl-devel; do
                rpm -q "$p" >/dev/null 2>&1 || missing+=("$p")
            done
            install() { sudo dnf install -y "$@"; } ;;
        *" arch "*)
            mapfile -t missing < <(pacman -T base-devel pkgconf wayland libxkbcommon alsa-lib systemd openssl || true)
            install() { sudo pacman -S --needed --noconfirm "$@"; } ;;
        *)
            echo "[system] Unrecognized distro '$ID': install the README Prerequisites by hand."; exit 1 ;;
    esac
    if [ ${#missing[@]} -eq 0 ]; then
        echo "[system] Native build dependencies present."
        exit 0
    fi
    echo "[system] Installing: ${missing[*]}"
    install "${missing[@]}"

# Toolchain components CI uses (fmt, clippy, wasm target)
[private]
_setup-rust:
    @command -v rustup >/dev/null || { echo "[rust] rustup not found: install it from https://rustup.rs, then re-run just setup"; exit 1; }
    rustup component add rustfmt clippy
    rustup target add wasm32-unknown-unknown

# Use the repo's pre-commit hook (fmt + clippy)
[private]
_setup-hooks:
    git config core.hooksPath .githooks

# Bevy CLI plus the wasm-bindgen-cli that matches Cargo.lock (cargo skips anything already installed)
[private]
_setup-web:
    #!/usr/bin/env bash
    set -euo pipefail
    wb_version="$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p' || true)"
    if [ -z "$wb_version" ]; then
        echo "[web] Could not find wasm-bindgen in Cargo.lock"; exit 1
    fi
    cargo install --locked wasm-bindgen-cli --version "$wb_version"
    cargo install --locked --git https://github.com/TheBevyFlock/bevy_cli --tag {{bevy_cli_tag}} bevy_cli

# Run the game (dynamic linking for fast recompiles)
run *ARGS:
    cargo run -F dynamic {{ARGS}}

# Fast compile check
check:
    cargo check

# Lint (must pass with zero warnings)
clippy:
    cargo clippy --all-targets --all-features -- -D warnings

# Run all tests (unit, integration, doctests)
test:
    cargo test --workspace

# Check formatting
fmt-check:
    cargo fmt --check

# Auto-format code
fmt:
    cargo fmt

# Build local API docs
doc:
    cargo doc --open

# Test the release recipes in a scratch repository, with gh stubbed (no network)
test-release:
    tests/release.sh

# Full CI check (runs format, clippy, tests, and the release test)
ci: fmt-check clippy test test-release

# Web dev build via Bevy CLI
web:
    bevy build web

# Optimized web release build
web-release:
    bevy build --release web

# Serve web build locally for browser testing (port 4000)
web-serve:
    bevy run web --port 4000

# Release, step 1: open the pull request "Release vX.Y.Z"; BUMP is patch, minor, or major, ISSUE the release issue (re-run to resume)
release BUMP ISSUE="":
    #!/usr/bin/env bash
    set -euo pipefail
    bump="{{BUMP}}"
    issue="{{ISSUE}}"
    case "$bump" in
        patch|minor|major) ;;
        *) echo "Usage: just release patch|minor|major [ISSUE]"; exit 1 ;;
    esac
    if ! [[ "$issue" =~ ^[0-9]*$ ]]; then
        echo "Usage: just release patch|minor|major [ISSUE], where ISSUE is the number of the release issue"; exit 1
    fi
    # Checked first: an unauthenticated gh would make every release look unpublished
    if ! gh auth status >/dev/null 2>&1; then
        echo "FAIL: gh is not logged in (run: gh auth login)"; exit 1
    fi
    bumped() {  # bumped X.Y.Z patch|minor|major -> X.Y.Z
        local major minor patch
        IFS=. read -r major minor patch <<< "$1"
        case "$2" in
            major) echo "$((major + 1)).0.0" ;;
            minor) echo "$major.$((minor + 1)).0" ;;
            patch) echo "$major.$minor.$((patch + 1))" ;;
        esac
    }
    # The last release may have been tagged on another machine
    git fetch -q --tags origin
    current="$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)"/\1/')"
    if ! [[ "$current" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        echo "FAIL: Cargo.toml version '$current' is not X.Y.Z"; exit 1
    fi
    if gh release view "v$current" >/dev/null 2>&1; then
        version="v$(bumped "$current" "$bump")"
        echo "=== Releasing $version (v$current + $bump) ==="
    else
        # Cargo.toml is at a version with no GitHub release: an earlier run was
        # interrupted after the bump, so finish that release instead of bumping again.
        previous="$(git tag --list 'v*.*.*' --sort=-v:refname | grep -vxF "v$current" | head -1 || true)"
        if [ -z "$previous" ]; then
            echo "FAIL: no earlier release tag to bump from"; exit 1
        fi
        expected="v$(bumped "${previous#v}" "$bump")"
        if [ "$expected" != "v$current" ]; then
            echo "FAIL: v$current is in progress, but $previous + $bump would be $expected."
            echo "      Re-run with the bump that started it, or discard the uncommitted bump."
            exit 1
        fi
        version="v$current"
        echo "=== Resuming $version ($previous + $bump) ==="
    fi
    # The newest pull request "Release vX.Y.Z" tells how far a release got
    prs="$(just _release-prs)"
    IFS=$'\t' read -r number state title url merge_sha <<< "${prs%%$'\n'*}"
    pr_version="${title#Release }"
    case "$state" in
        OPEN)
            if [ "$pr_version" != "$version" ]; then
                echo "FAIL: $title is in progress in #$number ($url): publish it first"; exit 1
            fi
            echo "[release] #$number \"$title\" is open: $url"
            echo "Next: when it is merged, run: just release-publish"
            exit 0 ;;
        MERGED)
            if ! gh release view "$pr_version" >/dev/null 2>&1; then
                if [ "$pr_version" != "$version" ]; then
                    echo "FAIL: $title (#$number) is merged but not published: run just release-publish"; exit 1
                fi
                just release-publish
                echo ""
                echo "=== $version released ==="
                exit 0
            fi ;;
    esac
    just _release-prep "$version"
    just _release-ship "$version" "$issue"

# Release, step 2: after the merge of "Release vX.Y.Z", tag its merge commit and publish the GitHub release (re-run to resume)
release-publish:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! gh auth status >/dev/null 2>&1; then
        echo "FAIL: gh is not logged in (run: gh auth login)"; exit 1
    fi
    prs="$(just _release-prs)"
    IFS=$'\t' read -r number state title url merge_sha <<< "${prs%%$'\n'*}"
    if [ -z "$number" ]; then
        echo "[publish] FAIL: no pull request \"Release vX.Y.Z\" (open one with: just release patch|minor|major)"; exit 1
    fi
    version="${title#Release }"
    if gh release view "$version" >/dev/null 2>&1; then
        echo "[publish] $version is already released: nothing to publish."
        exit 0
    fi
    if [ "$state" != "MERGED" ] || [ -z "$merge_sha" ]; then
        echo "[publish] FAIL: #$number \"$title\" is not merged ($state): $url"
        echo "          It merges once its checks and riff/verify pass. Then run just release-publish again."
        exit 1
    fi
    just _release-publish "$version" "$merge_sha"

# The pull requests "Release vX.Y.Z", newest first: number, state, title, URL and merge commit, tab-separated
[private]
_release-prs:
    #!/usr/bin/env bash
    set -euo pipefail
    gh pr list --base main --state all --limit 100 --json number,state,title,url,mergeCommit \
        -q '.[] | select(.title | test("^Release v[0-9]+\\.[0-9]+\\.[0-9]+$"))
            | [.number, .state, .title, .url, (.mergeCommit.oid // "")] | @tsv'

# Prep: pre-flight checks, CI, version bump, changelog, editor, cargo fmt
[private]
_release-prep VERSION:
    #!/usr/bin/env bash
    set -euo pipefail
    version="{{VERSION}}"
    bare_version="${version#v}"
    current="$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)"/\1/')"
    if [ "$current" = "$bare_version" ]; then
        echo "[prep] Cargo.toml already at $bare_version — skipping."
        exit 0
    fi
    echo "[prep] v$current → $version"
    # Pre-flight: fail before anything changes
    branch="$(git branch --show-current)"
    if [ "$branch" != "main" ]; then
        echo "[prep] FAIL: on branch '$branch', releases are cut from main"; exit 1
    fi
    if [ -n "$(git status --porcelain)" ]; then
        echo "[prep] FAIL: working tree is not clean"; exit 1
    fi
    git fetch -q origin main
    if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]; then
        echo "[prep] FAIL: main is not in sync with origin/main (pull or push first)"
        git status -sb | head -1
        exit 1
    fi
    if git rev-parse -q --verify "refs/tags/$version" >/dev/null; then
        echo "[prep] FAIL: tag $version already exists locally"; exit 1
    fi
    if git ls-remote --exit-code --tags origin "refs/tags/$version" >/dev/null; then
        echo "[prep] FAIL: tag $version already exists on origin"; exit 1
    fi
    if git rev-parse -q --verify "refs/heads/release-$version" >/dev/null; then
        echo "[prep] FAIL: branch release-$version already exists locally (git branch -D release-$version)"; exit 1
    fi
    if git ls-remote --exit-code --heads origin "refs/heads/release-$version" >/dev/null; then
        echo "[prep] FAIL: branch release-$version already exists on origin (git push origin --delete release-$version)"; exit 1
    fi
    echo "[prep] Pre-flight passed."
    echo "[prep] Running CI (this may take a minute)..."
    ci_log="${TMPDIR:-/tmp}/release-ci.log"
    if ! just ci > "$ci_log" 2>&1; then
        echo "[prep] FAIL: CI failed. See $ci_log for details."
        tail -20 "$ci_log"
        exit 1
    fi
    echo "[prep] CI passed."
    # Bump Cargo.toml version
    sed -i "0,/^version = \"$current\"/s//version = \"$bare_version\"/" Cargo.toml
    # Record the new version in Cargo.lock too, or CI's --locked builds fail on the release commit
    cargo update --workspace --quiet
    echo "[prep] Bumped Cargo.toml and Cargo.lock to $bare_version"
    # Auto-generate changelog draft from commits since last tag
    last_tag="$(git describe --tags --abbrev=0)"
    commits="$(git log --oneline "$last_tag"..HEAD)"
    changelog_section="## $version\n\n"
    while IFS= read -r line; do
        msg="${line#* }"
        changelog_section+="- $msg\n"
    done <<< "$commits"
    sed -i "/^# Changelog$/a\\\\n${changelog_section}" CHANGELOG.md
    echo "[prep] Drafted changelog from $(echo "$commits" | wc -l) commits — opening editor."
    ${EDITOR:-vi} CHANGELOG.md
    cargo fmt --quiet
    echo "[prep] Done."

# Ship: test gate, then commit on the branch release-vX.Y.Z, push it, and open its pull request (main stays as it is)
[private]
_release-ship VERSION ISSUE="":
    #!/usr/bin/env bash
    set -euo pipefail
    version="{{VERSION}}"
    issue="{{ISSUE}}"
    branch="release-$version"
    # riff reads the item of a pull request from its trailers Issue and
    # Milestone; the wave is the N of the issue's milestone "Wave N[: name]"
    milestone=""
    wave=""
    if [ -n "$issue" ]; then
        if ! milestone="$(gh issue view "$issue" --json milestone -q '.milestone.title // ""')"; then
            echo "[ship] FAIL: could not read the milestone of the issue #$issue"; exit 1
        fi
        if [[ "$milestone" =~ ^Wave\ ([0-9]+)(:.*)?$ ]]; then
            wave="${BASH_REMATCH[1]}"
        fi
    fi
    if [ "$(git branch --show-current)" = "$branch" ] && [ -z "$(git status --porcelain)" ]; then
        echo "[ship] $branch is already committed — pushing."
    else
        if [ "$(git branch --show-current)" != "main" ]; then
            echo "[ship] FAIL: on branch '$(git branch --show-current)', expected main with the bump, or $branch"; exit 1
        fi
        # Test gate
        echo ""
        echo "[ship] === Test before release ==="
        echo "  Native:  just run       (in another terminal)"
        echo "  Web:     just web-serve  (in another terminal)"
        echo ""
        read -p "Continue with release? [y/N] " answer
        if [ "$answer" != "y" ] && [ "$answer" != "Y" ]; then
            echo "[ship] Aborted. Changes are unstaged — review or discard with: git checkout -- ."
            exit 1
        fi
        git switch -q -c "$branch"
        git add CHANGELOG.md Cargo.toml Cargo.lock
        git diff --cached --quiet || git commit -q -m "Release $version"
    fi
    git push -q -u origin "$branch"
    body="The version bump to $version and its changelog, from \`just release\`."
    [ -z "$issue" ] || body="Closes #$issue"$'\n\n'"$body"
    body+=$'\n\n'"After the merge, \`just release-publish\` tags the merge commit $version and publishes the GitHub release."
    [ -z "$wave" ] || body+=$'\n\n'"Issue: #$issue"$'\n'"Milestone: Wave $wave"
    url="$(gh pr create --base main --head "$branch" --title "Release $version" --body "$body")"
    commit="$(git rev-parse --short HEAD)"
    git switch -q main
    echo "[ship] Pushed $branch and opened its pull request; main is unchanged."
    echo ""
    echo "=== Release $version: $url ==="
    echo "Next: when its checks and riff/verify pass, it merges. Then run: just release-publish"
    if [ -n "$wave" ]; then
        echo "Ask riff to verify it:"
        echo "  riff post --to repo=n8behavior/bevy-td-sandbox,lead=true \"verify request: issue-$issue, branch $branch, commit $commit\""
    elif [ -n "$issue" ]; then
        echo "The issue #$issue is in no wave (milestone: ${milestone:-none}), so the pull request has no trailers Issue and Milestone, and riff cannot report its verify."
    else
        echo "With no release issue, the pull request has no trailers Issue and Milestone, and riff cannot report its verify."
    fi

# Publish: tag the merge commit of the release, wait for its CI, create the GitHub release
[private]
_release-publish VERSION SHA:
    #!/usr/bin/env bash
    set -euo pipefail
    version="{{VERSION}}"
    sha="{{SHA}}"
    if gh release view "$version" >/dev/null 2>&1; then
        echo "[publish] Release $version already exists — skipping."
        exit 0
    fi
    # Tag only the merged release commit: on main, with the version in its Cargo.toml
    git fetch -q --tags origin main
    if ! git merge-base --is-ancestor "$sha" origin/main 2>/dev/null; then
        echo "[publish] FAIL: the merge commit $sha is not on origin/main"; exit 1
    fi
    released="$(git show "$sha:Cargo.toml" | grep '^version' | head -1 | sed 's/.*"\(.*\)"/\1/')"
    if [ "v$released" != "$version" ]; then
        echo "[publish] FAIL: Cargo.toml at $sha has version $released, not ${version#v}"; exit 1
    fi
    if git rev-parse -q --verify "refs/tags/$version" >/dev/null; then
        if [ "$(git rev-parse "$version^{commit}")" != "$sha" ]; then
            echo "[publish] FAIL: tag $version exists, but not on the merge commit $sha"; exit 1
        fi
    else
        git tag -a "$version" "$sha" -m "Release $version"
        echo "[publish] Tagged the merge commit $sha as $version."
    fi
    if ! git ls-remote --exit-code --tags origin "refs/tags/$version" >/dev/null; then
        git push -q origin "refs/tags/$version"
        echo "[publish] Pushed the tag $version."
    fi
    # watch_run RUN_ID [LOG]: succeeds only if the run concluded with success.
    # gh run watch also exits non-zero on GitHub API errors (an HTTP 502 cut the
    # v0.5.0 CI watch short while the run was still green), so the verdict comes
    # from the run itself and a lost watch is resumed.
    watch_run() {
        local id="$1" log="${2:-}" state
        while true; do
            if [ -n "$log" ]; then
                gh run watch "$id" > "$log" 2>&1 || true
            else
                gh run watch "$id" || true
            fi
            state="$(gh run view "$id" --json status,conclusion -q '.status + " " + .conclusion' 2>/dev/null || true)"
            case "$state" in
                "completed success") return 0 ;;
                completed*) return 1 ;;
            esac
            echo "[publish] Lost the watch on run $id (${state:-no status}); retrying in 10s..."
            sleep 10
        done
    }
    echo "[publish] Waiting for CI..."
    # Wait for a non-cancelled CI run to appear
    run_id=""
    elapsed=0
    while [ -z "$run_id" ] && [ $elapsed -lt 120 ]; do
        run_id="$(gh run list --commit "$sha" --workflow CI \
            --json databaseId,conclusion \
            -q '[.[] | select(.conclusion != "cancelled")] | .[0].databaseId' \
            2>/dev/null || echo "")"
        [ -z "$run_id" ] || [ "$run_id" = "null" ] && run_id="" && sleep 5 && elapsed=$((elapsed + 5))
    done
    if [ -z "$run_id" ]; then
        echo "[publish] FAIL: CI run of $sha not found after 120s (see: gh run list --commit $sha)"; exit 1
    fi
    echo "[publish] Watching CI run $run_id..."
    if ! watch_run "$run_id"; then
        echo "[publish] FAIL: CI failed. Fix, then re-run just release-publish to finish $version"; exit 1
    fi
    echo "[publish] CI passed. Creating GitHub release..."
    gh release create "$version" \
        --title "$version" \
        --notes "See [CHANGELOG.md](https://github.com/n8behavior/bevy-td-sandbox/blob/main/CHANGELOG.md) for details."
    echo "[publish] Release created — waiting for deploy..."
    # Watch the Release workflow run for this tag; matching headBranch keeps it
    # from picking up the previous release's (already finished) deploy run
    deploy_id=""
    elapsed=0
    while [ -z "$deploy_id" ] && [ $elapsed -lt 120 ]; do
        deploy_id="$(gh run list --workflow Release --json databaseId,event,headBranch \
            -q ".[] | select(.event == \"release\" and .headBranch == \"$version\") | .databaseId" \
            2>/dev/null | head -1 || echo "")"
        [ -z "$deploy_id" ] && sleep 2 && elapsed=$((elapsed + 2))
    done
    if [ -z "$deploy_id" ]; then
        echo "[publish] WARNING: Deploy workflow not found. Check manually: gh run list --limit 3"
        exit 0
    fi
    deploy_log="${TMPDIR:-/tmp}/release-deploy-watch.log"
    echo "[publish] Watching deploy run $deploy_id..."
    if ! watch_run "$deploy_id" "$deploy_log"; then
        echo "[publish] FAIL: Deploy failed. See $deploy_log for details."
        tail -20 "$deploy_log"
        exit 1
    fi
    echo "[publish] Deploy complete — live on itch.io."
