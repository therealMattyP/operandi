#!/bin/sh
# Refuses commits whose author or committer email is a placeholder, such as
# "x@x" (12-19). GitHub credits a commit to whichever account has its email
# on file, so a made-up address can put a stranger on the contributor list:
# 32 merge-train commits made as "x <x@x>" (12-14..16) were credited to an
# unrelated account that way, and only a history rewrite could undo it.
#
#   scripts/check-commit-emails.sh <rev-list args...>   check commits
#   scripts/check-commit-emails.sh --email <address>    check one address
#
# An email passes when it looks like a real address on a real domain:
# name@domain.tld, where the domain has a dot and isn't a machine-local or
# documentation-only name (.local, localhost, example.com, ...). GitHub's
# noreply addresses (123+name@users.noreply.github.com) pass.
# Merge commits are checked too: a merge-train merge carries the email of
# whoever ran the train.
set -eu

bad_email() {
    e=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]')
    printf '%s' "$e" | grep -Eq '^[^@[:space:]]+@[a-z0-9-]+(\.[a-z0-9-]+)*\.[a-z]{2,}$' || return 0
    case "$e" in
        *@localhost* | *.local | *.localdomain | *.lan | *.home | *.internal | \
            *@example.com | *@example.org | *@example.net | *.invalid | *.test)
            return 0 ;;
    esac
    return 1
}

if [ "${1:-}" = --email ]; then
    if bad_email "${2:-}"; then
        echo "'${2:-}' doesn't look like a real email address." >&2
        exit 1
    fi
    exit 0
fi
if [ $# -lt 1 ]; then
    echo "usage: scripts/check-commit-emails.sh <rev-list args...> | --email <address>" >&2
    exit 2
fi

shas=$(git rev-list "$@")
failed=0
for sha in $shas; do
    for who in author committer; do
        if [ "$who" = author ]; then fmt='%ae'; else fmt='%ce'; fi
        email=$(git log -1 --format="$fmt" "$sha")
        if bad_email "$email"; then
            echo "::error::Commit $(git log -1 --format='%h %s' "$sha") has $who email '$email', which isn't a real address."
            failed=1
        fi
    done
done
if [ "$failed" = 1 ]; then
    echo "Use your real email or your GitHub noreply address (git config user.email), then"
    echo "fix the commits listed above (git commit --amend --reset-author -s for the last one)."
    echo "GitHub credits a commit to whoever owns its email, so a made-up one credits a stranger."
    exit 1
fi
echo "All commit emails look real."
