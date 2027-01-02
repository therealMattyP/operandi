# Common requests: full steps

Moved out of AGENTS.md (2026-12-18) so agents load it only when the task needs it. Read it when the maintainer asks for a bug check, PR check, merge or test build. AGENTS.md's short rules still apply; where they differ, AGENTS.md wins.

## Common requests (the maintainer's shorthand)

The maintainer often asks in a few words. This is what each phrase means.
Machine names, addresses and the current queue are in the private status
file on the maintainer's Mac (`~/Developer/Operandi-Handoff/STATUS.md`),
never in this repository. Record the time of each check there ("Last bug
check: ...", "Last PR check: ...") so the next "new" means "since then".

### "Check for bug reports" / "grab the new bugs"

1. Pull in waiting Discord posts first. GitHub's 15-minute timer is
   unreliable and can go hours without running, so start it by hand:
   `gh workflow run discord-bugs.yml -f mode=intake -f dry_run=false`,
   then wait for it: `gh run watch $(gh run list -w discord-bugs.yml -L 1 --json databaseId -q '.[0].databaseId')`.
2. List new, unclaimed reports that are worked on now: bugs, and Modo
   gaps in modeling tools, UV tools or the UI. During the feature freeze, anything
   labelled `post-freeze` (ideas, and Modo gaps in other areas) waits and
   is not picked up. Discord ones also carry `discord`; see
   [docs/DISCORD_BUGS.md](docs/DISCORD_BUGS.md) for how reports are sorted.
   `gh issue list --search 'is:open no:assignee label:bug,"modo gap" -label:post-freeze created:>=<last check, YYYY-MM-DDTHH:MM:SSZ>' --json number,title,labels,createdAt`.
   Also read new comments on bugs you already claimed.
3. Skip any issue that is assigned to someone, or that a contributor
   claimed in a comment or already has an open pull request for
   (`gh pr list --search "<issue number>"`). Skip `possible duplicate`
   ones until you have checked the original.
4. Report to the maintainer: one line per bug (number, what's wrong,
   rough size), plus which you suggest for the next batch.
5. Before working one, claim it: `gh issue edit <n> --add-assignee manfriday`
   and `gh issue comment <n> -b "Claimed; working on it."`. Fix about
   five per batch, on one branch, one pull request (a fresh regression can
   go alone, right away). A pull request that fixes an issue says
   `Fixes #<n>` so it closes on merge.

### "Grab the new PRs" / "check the PRs"

1. `gh pr list --search "updated:>=<last check>" --json number,title,author,isDraft,mergeable,updatedAt`.
2. For each one, report in a line or two:
   - what it does, in plain words, and who opened it;
   - checks: `gh pr checks <n>` (green, failing, still running);
   - conflicts with `main` (`mergeable` is `CONFLICTING`): the author
     merges `main` in, never a rebase;
   - rule problems, using [docs/CODE_REVIEW.md](docs/CODE_REVIEW.md):
     the function-size limit and "split when touched" (the
     `split-when-touched` check; a function on
     `scripts/function-size-allowlist.txt` is split in its own pull request
     first), code style, the UI bible ([docs/UI_BIBLE.md](docs/UI_BIBLE.md)),
     huge-scene numbers for speed work, and any move *away* from the
     researched behaviour (turned down until discussed; the research wins).
3. End with the list that is **ready for "merge it"**: green, no
   conflicts, no open rule problem. Don't merge anything on your own.
4. Review comments on contributors' pull requests only when the
   maintainer asks.

### "Merge it" / "merge what's ready"

Only pull requests the maintainer approved with those words, with green
checks. Never without that OK. Never rebase anyone's branch.

1. Wait your turn: no other merge check running (the status file says
   who is merging).
2. Pick the back-out tag name and check it's free:
   `git ls-remote --tags origin 'pre-train-<mon><dd>-*'` (for example
   `pre-train-dec08-a`; take the next unused letter).
3. Build and check the train (all approved PRs together):
   `OPERANDI_SPECS=~/Developer/Operandi-specs-train scripts/merge-train.sh --push <n> <n> ...`.
   It merges them on top of `origin/main`, pushes `merge-train/<date-time>`
   so GitHub's quick checks run, starts the Linux tests in WSL
   (`scripts/linux-check.sh`; name the machine with
   `OPERANDI_LINUX_WSL=<login>`), and runs the Mac half (`scripts/merge-check.sh`,
   which skips the Mac half by itself for docs-only trains). One branch
   alone: `OPERANDI_MERGE_CHECK_COMMIT=origin/<branch> OPERANDI_SPECS=~/Developer/Operandi-specs-train scripts/merge-check.sh`.
   A branch with new saved data (a new `.feature` file) always goes through
   `merge-train.sh`, alone or not: that gives it its scene file version.
   On a train branch you merged by hand, run
   `git merge --ff-only "$(scripts/scene-features.py record)"` after the last
   merge. After backing a feature out, leave its
   line in `numbers.txt`.
4. It must end with zero failures, and the train branch's gating cloud jobs
   (quick checks, USD conformance, sign-off, split when touched) must be
   green. The Linux tests in WSL must pass too; if that machine is off, run
   CI by hand on the train branch and wait for its "Linux" job.
   If `main` moves while the check runs, say so and rerun once on the new
   `main`. If it fails, the script prints two halves to try (split and
   bisect); tell the maintainer which pull request broke it.
5. Land it:
   ```
   git fetch origin main
   git tag <tag> origin/main && git push origin <tag>
   git push origin <train commit>:main
   ```
   The push is a fast-forward; if it is refused, `main` moved: start over
   from step 3. If the push is blocked, give the maintainer ONE paste that
   first checks `git rev-parse origin/main` is still the commit you
   tested on, then does the three lines above.
6. Report: the new `main` id, the tag, and one undo line per pull request,
   `git revert -s -m 1 <its merge commit in the train>`
   (`git log --merges --oneline <tag>..origin/main` lists them). Then
   remove your train worktree and branches you made.

### "Make a test build"

Test builds are local until the maintainer has checked one by hand and
approved it (the maintainer, 2026-12-16). Every night main moved and the
tests passed, the nightly run builds main for Mac, Windows and Linux into
`~/Developer/Operandi-Builds/nightly/<date> <commit>/` (Windows also
unzipped on the Windows machine) with a `CHECK.md` "what to check" list:
the open Things to try cards for the pull requests merged since the public
build, then the list of those pull requests
(`scripts/nightly-test-build.sh`; `latest-test-build.md` in the test
results folder says where). For one in between, run
`OPERANDI_WINDOWS_SSH=<Windows machine from the status file> scripts/test-build.sh`;
it builds and publishes nothing.

When you add or change a Things to try card, also replace the cards' JSON
in `~/Developer/Operandi-Handoff/things-to-try.html` (on the maintainer's
Mac) so the next list has it.

**"Publish it" / "push the test build"**: only for the build the
maintainer approved, in his own words. Upload that same build, no rebuild:
`scripts/test-build.sh --publish "<its folder>"`. It refuses a build that
lacks any of the three systems. Report the commit and the release link.

Only these public test releases go on GitHub Releases (the maintainer,
2026-12-09). A build of a branch the maintainer wants to try first
stays local: `scripts/test-build.sh <branch> --platforms mac,windows`,
then put the Mac app in the build output folder next to
the checkout and unzip the Windows build into a folder on the Windows
machine (both named after the branch and commit), and give the
maintainer the two paths.
