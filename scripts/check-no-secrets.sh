#!/usr/bin/env bash

set -euo pipefail

failed=0

if git ls-files --error-unmatch .env >/dev/null 2>&1; then
  echo "secret guard: .env must not be tracked"
  failed=1
fi

if git ls-files | grep -E '(^|/)\.env($|\.)' | grep -v '^\.env\.example$' >/dev/null; then
  echo "secret guard: an unapproved environment file is tracked"
  failed=1
fi

if [[ -f .env.example ]] && awk -F= '
  $1 == "TG_API_ID" { id = 1; if ($2 != "") { bad = 1 } }
  $1 == "TG_API_HASH" { hash = 1; if ($2 != "") { bad = 1 } }
  END { exit !(id && hash) || bad }
' .env.example; then
  :
else
  echo "secret guard: .env.example must contain empty Telegram placeholders"
  failed=1
fi

if git grep -q -E 'TG_API_ID[[:space:]]*=[[:space:]]*[0-9]{4,}' -- ':!.env.example'; then
  echo "secret guard: non-placeholder Telegram API ID assignment found"
  failed=1
fi

if git grep -q -E 'TG_API_HASH[[:space:]]*=[[:space:]]*[[:alnum:]]{16,}' -- ':!.env.example'; then
  echo "secret guard: non-placeholder Telegram API hash assignment found"
  failed=1
fi

if (( failed != 0 )); then
  exit 1
fi

echo "secret guard: PASS"
