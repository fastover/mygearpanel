#!/bin/sh
# The one commit message rule (Conventional Commits), used by the local
# commit-msg hook (.githooks/commit-msg) and by the "commit messages" CI job.
#
# Usage:
#   sh scripts/check-commit-msg.sh FILE      check the message in FILE
#   sh scripts/check-commit-msg.sh --range BASE..HEAD
#                                            check every commit in a range
#
# The subject (first line that is not empty and not a `#` comment) must look
# like `type(scope)!: description`; scope and `!` are optional. Also
# accepted: merge commits, `git revert` messages and `fixup!`/`squash!`/
# `amend!` messages for `git rebase --autosquash`. The types and why they
# exist: CONTRIBUTING.md, "Commits". POSIX sh: it runs in Git for Windows'
# sh as well as on Linux.

types='feat|fix|perf|refactor|test|docs|chore|ci|build|style|revert'
pattern="^($types)(\([a-z0-9][a-z0-9._/-]*\))?!?: [^ ].*"
special='^(Merge |Revert "|(fixup|squash|amend)! )'

# check_subject SUBJECT: prints an explanation and returns 1 when it fails.
check_subject() {
    if printf '%s\n' "$1" | grep -Eq -e "$pattern" -e "$special"; then
        return 0
    fi
    echo "Not a Conventional Commits subject: \"$1\"" >&2
    echo "Expected: type(scope)!: description   (scope and ! optional)" >&2
    echo "Types: $(printf '%s' "$types" | sed 's/|/, /g')" >&2
    echo "Example: fix(cli): exit with code 2 on an unknown command" >&2
    return 1
}

# subject_of FILE: the first line that is neither empty nor a comment.
subject_of() {
    sed -e '/^#/d' -e '/^[[:space:]]*$/d' "$1" | head -n 1
}

if [ "${1:-}" = "--range" ] && [ -n "${2:-}" ]; then
    # A range git cannot resolve is an error, not "no commits to check".
    commits=$(git rev-list "$2") || exit 2
    failed=0
    for commit in $commits; do
        subject=$(git log -1 --format=%s "$commit")
        if ! check_subject "$subject"; then
            echo "  in commit $commit" >&2
            failed=1
        fi
    done
    exit "$failed"
elif [ $# -eq 1 ] && [ -f "$1" ]; then
    check_subject "$(subject_of "$1")"
    exit $?
fi
echo "usage: $0 FILE | --range BASE..HEAD" >&2
exit 2
