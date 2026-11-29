# Release Process

## Quick start

A release takes two steps, because `main` takes changes only through
pull requests:

```bash
just release minor     # 1. opens the pull request "Release v0.7.0"
                       #    (its checks and riff/verify pass, and it merges)
just release-publish   # 2. tags the merge commit v0.7.0 and publishes the GitHub release
```

The bump is `patch` (0.6.0 → 0.6.1), `minor` (0.6.0 → 0.7.0) or `major`
(0.6.0 → 1.0.0). The new version comes from bumping the `Cargo.toml`
version. You can't pass a version string.

With riff, file the release issue first and pass its number:
`just release minor 999999` (see [The release issue](#the-release-issue)).

## Why two steps

The ruleset "riff" on `main` refuses a direct push. It takes only squash
merges of pull requests, with the checks Test, Check web, Clippy lints,
Format and riff/verify. So the release commit goes to `main` in a pull
request, like any other change. The tag and the GitHub release come after
its merge.

## Step 1: `just release BUMP [ISSUE]`

1. **Pre-flight**: before changing anything, it checks that you're on `main` with a clean tree, `gh` is logged in, `main` matches `origin/main` (after a fetch), no release is in progress (no open pull request "Release vX.Y.Z"), and neither the tag nor the branch `release-vX.Y.Z` exists locally or on origin. Then it runs `just ci`.
2. **Prep**: it bumps the version in `Cargo.toml` and `Cargo.lock`, drafts the changelog from the commits since the last tag, and opens `$EDITOR`.
3. **Test gate**: it pauses so you can test native (`just run`) and web (`just web-serve`).
4. **Pull request**: it commits "Release vX.Y.Z" on a new branch `release-vX.Y.Z`, pushes the branch, opens the pull request "Release vX.Y.Z" into `main` (with the trailers of the [release issue](#the-release-issue)), and switches back to `main`. Nothing changes on `main`. The last lines say what comes next.

The pull request merges like any other, after its checks and riff/verify
pass.

## Step 2: `just release-publish`

After the merge, run `just release-publish` on any branch. It finds the
newest pull request "Release vX.Y.Z", and:

1. refuses when that pull request is not merged;
2. checks that its merge commit is on `origin/main` and has the version in `Cargo.toml`;
3. tags the merge commit with the annotated tag `vX.Y.Z` and pushes the tag (only the tag);
4. waits for the CI run of the merge commit;
5. creates the GitHub release, and watches the Release workflow.

The GitHub release triggers the Release workflow. It builds four platforms (web, Windows, Mac, Linux), attaches each zip to the GitHub release as `bevy-td-sandbox-<platform>.zip`, checks the three desktop binaries, and pushes each zip to its own itch.io channel (`web`, `windows`, `mac`, `linux`). itch.io receives the builds only when all four built and the check passed.

Afterwards, `git pull` on `main` gets the release commit.

## The release issue

The pull request needs riff/verify, and riff verifies an issue. So with
riff, file a release issue before step 1, as #119 did for v0.6.0:

1. File the issue "Release vX.Y.Z", and put it in the milestone of the current wave (`Wave W: name`). Its `## Done when` asks for the bump and the changelog: `Cargo.toml` and the root package in `Cargo.lock` at X.Y.Z, `CHANGELOG.md` with a section `## vX.Y.Z` with a line for each commit since the last tag, and the CI of the pull request passes.
2. Hold it, so that no worker builds it: `riff plan hold issue-N mike releases it with just release`.
3. Run `just release BUMP N`. The pull request says `Closes #N`, and ends with the trailers that riff reads to find the item of a pull request, as on every worker's pull request:
   ```
   Issue: #N
   Milestone: Wave W
   ```
   `W` comes from the milestone of the issue. With no issue, or an issue in no wave, the pull request has no trailers, and riff cannot report its verify. The last lines of step 1 say so.
4. Ask riff for the verify. Step 1 prints the line to run, with the branch and its commit:
   `riff post --to repo=n8behavior/bevy-td-sandbox,lead=true "verify request: issue-N, branch release-vX.Y.Z, commit SHA"`

## Resume

If a release is interrupted, re-run the same `just release BUMP` and it
picks up where it stopped:

- Before the pull request: while `Cargo.toml` is at a version with no GitHub release yet, it finishes that release instead of bumping again. It refuses if the bump you pass doesn't match the one that started it.
- While the pull request is open: it says so, and stops.
- After the merge: it runs `just release-publish`.

`just release-publish` can be re-run too: it keeps a tag that is already
on the merge commit, and stops when the GitHub release exists.

## Testing the release recipes

`just test-release` (part of `just ci`) runs both steps in a scratch
repository. A bare repository stands in for origin, and stubs stand in
for `gh`, `cargo` and `just ci`, so nothing goes to GitHub. It checks the
commands: that step 1 pushes only the branch and opens the pull request
with its trailers, and that step 2 refuses an unmerged pull request and
tags only its merge commit. `RELEASE_TEST_VERBOSE=1 just test-release`
also shows each step's output and its `gh` and `git` commands.

## What to test before confirming

When the script pauses at "Continue with release?", test in separate terminals:

- [ ] **Native** (`just run`): terrain visible, enemies spawn/path, towers fire, audio works
- [ ] **Web** (`just web-serve` → http://localhost:4000): same checks plus browser console (F12) shows "Generated terrain:" log with no unexpected warnings

## Post-release

1. Watch workflows: `gh run list --limit 3`
2. After the Release workflow completes, verify the itch.io web build loads and plays correctly
3. From the itch.io page, download and start each desktop build on its platform: Windows, a Mac, and Linux. The Mac and Windows builds are unsigned, so the first launch needs the steps in README.md ("Desktop downloads")
4. Verify the web, Windows, Mac and Linux zips are attached to the GitHub release
