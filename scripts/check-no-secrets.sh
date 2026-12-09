#!/usr/bin/env bash

set -euo pipefail

failed=0

if git ls-files --error-unmatch .env >/dev/null 2>&1; then
  echo "secret guard: .env must not be tracked"
  failed=1
fi

while IFS= read -r env_file; do
  [[ -z "$env_file" || ! -e "$env_file" ]] && continue
  echo "secret guard: an unapproved environment file is tracked"
  failed=1
done < <(git ls-files | grep -E '(^|/)\.env($|\.)' || true)

if git grep -q -E '(TG_API_ID|WALLE_TELEGRAM_API_ID)[[:space:]]*=[[:space:]]*[0-9]{4,}' -- ':!docs/**'; then
  echo "secret guard: non-placeholder Telegram API ID assignment found"
  failed=1
fi

if git grep -q -E '(TG_API_HASH|WALLE_TELEGRAM_API_HASH)[[:space:]]*=[[:space:]]*[[:alnum:]]{16,}' -- ':!docs/**'; then
  echo "secret guard: non-placeholder Telegram API hash assignment found"
  failed=1
fi

if (( failed != 0 )); then
  exit 1
fi

echo "secret guard: PASS"
