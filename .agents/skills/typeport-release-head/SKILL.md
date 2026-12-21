---
name: typeport-release-head
description: Choose a version, validate, tag and publish the latest committed Typeport main revision, then verify GitHub Actions and the Windows amd64 release assets. Use when asked to release Typeport HEAD or prepare a release dry run.
---

# Release Typeport HEAD

Work from the root of `yomon8/typeport`. Only a request to publish authorizes pushing main and the release tag. For preparation or a dry run, stop after local verification. Editing this skill or the workflow does not authorize publication.

## Identify the release

- Read `AGENTS.md` and `.github/workflows/release.yml`. Check `git status -sb`, confirm the origin repository and capture the full `main` HEAD SHA. Inspect the remote main and tags, fetch missing history, and check published releases and drafts with `gh`. Require a fast-forward or identical remote main. If this SHA is already tagged, check the existing run and release before considering another version.
- Exclude uncommitted changes from the release. If the checkout has unrelated changes, validate the captured commit in a clean temporary worktree. Never discard files or make a release commit. If the requested content is missing from HEAD, resolve the intended revision first.
- Use Linux with the pinned rustup toolchain, MinGW-w64, binutils, Node 24, npm, Make and Playwright. Before publication work, check `gh auth status -h github.com`, access to the repository and `git push --dry-run origin "$sha:refs/heads/main"`. Resolve missing credentials before expensive builds.
- Review commits and diffs since the latest stable release. Start with `v0.1.0` if there is none. For stable releases use canonical `vX.Y.Z`. Bump minor for new features, patch for fixes, tooling or docs, and major for breaking changes once at 1.0. Before 1.0 use minor for breaking changes. Honor an explicit valid version, including a requested prerelease such as `v0.2.0-rc.1`. Confirm it is newer than the latest stable version and unused locally, on origin and in GitHub Releases. Advance an occupied automatic choice to the next available version. Report conflicts for explicit versions. Announce the version, rationale and SHA.

## Verify locally

Use `make setup` and install Chromium as documented when needed. Run these serially because the builds share embedded assets. Set `version` to the selected tag.

```sh
set -eu
make test
make lint
make test-e2e
make dist VERSION="$version"
(
  cd dist
  binary="typeport_${version}_windows_amd64.exe"
  sha256sum "$binary" | diff - "checksums_${version}.txt"
  bash ../scripts/check-exe.sh "$binary" "$sha"
)
```

Confirm Windows amd64, only system DLL imports, the captured revision and a native build. The Release workflow checks version, help and HTTPS responses from the exact packaged exe on Windows. Stop on failure. A source fix requires a new target SHA and validation.

## Publish and verify

1. For an authorized release, recheck HEAD, remote main, tags and releases. Push the captured SHA to main by fast-forward if needed. Verify remote main equals the SHA. Create an annotated tag with `git tag -a "$version" "$sha" -m "$version"` and push only `git push origin "refs/tags/$version"`. Verify the peeled remote tag SHA. Never force-push or move a tag.
2. Match the Release workflow run by tag and SHA using `gh run list --workflow release.yml --commit "$sha" --event push`. Follow its ID with `gh run watch "$id" --exit-status`. Verify Linux and Windows CI, packaging, Windows smoke test and publication. On a timeout or partial failure, inspect the existing tag, run and draft before resuming. Avoid duplicate tags and manual publication around the workflow.
3. Check `gh release view "$version" --json tagName,isDraft,isPrerelease,assets,url`. Expect a published release with exactly the Windows amd64 exe and checksum file above. Download the two published assets to a fresh temporary directory and repeat the checksum comparison. Verify both GitHub asset SHA-256 digests against the downloaded files. For stable releases confirm the public `repos/yomon8/typeport/releases/latest` endpoint returns this tag and both digests. A prerelease must stay out of the stable channel.

Report the version, SHA, actual validation results, run and release links, assets, and any outstanding checks. Distinguish a dry run, a pushed tag, and a verified publication.
