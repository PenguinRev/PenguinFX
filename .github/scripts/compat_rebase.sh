#!/usr/bin/env bash
# Rebase open compat intake PRs onto main after main moves.
#
# A rebase that lands cleanly is force-pushed back. A rebase that conflicts is
# left alone and labelled for a human. A rebase that lands but leaves the same
# (platform, build) registered twice means another PR already covered it, so the
# PR is closed instead of merged.
set -euo pipefail

git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"

git fetch --quiet origin main

rows=$(gh pr list --label compat --state open --json number,headRefName \
  --jq '.[] | "\(.number) \(.headRefName)"')

if [ -z "$rows" ]; then
  echo "compat: 没有挂着的 intake PR"
  exit 0
fi

while read -r number branch; do
  [ -n "$number" ] || continue
  echo "compat: rebase #$number ($branch)"

  if ! git fetch --quiet origin "$branch"; then
    echo "compat: 取不到 $branch，跳过"
    continue
  fi

  git checkout --quiet -B "$branch" "origin/$branch"

  if ! git rebase --quiet origin/main; then
    git rebase --abort || true
    gh label create "compat:needs-rebase" --color ededed --force
    gh pr edit "$number" --add-label "compat:needs-rebase"
    gh pr comment "$number" --body "rebase 到 main 有冲突，需要人工处理。"
    continue
  fi

  if ! python3 .github/scripts/compat_intake.py verify; then
    git checkout --quiet main
    gh pr close "$number" --delete-branch \
      --comment "该构建已在 main 中登记，关闭此 PR。"
    continue
  fi

  git push --quiet --force-with-lease origin "$branch"
done <<< "$rows"
