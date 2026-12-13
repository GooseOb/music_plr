#!/usr/bin/env bash
# Enforce the documentation budgets and keep the AI docs honest:
#   1. AGENTS.md and every docs/ai/*.md stay within their size budget.
#   2. Every backticked identifier in the docs still exists somewhere in src/.
#   3. Every backticked source path in the docs still resolves under src/.
#   4. The doc map in AGENTS.md and the files in docs/ai/ agree.
#
# Runs without a Rust toolchain, so it can be a fast CI job of its own.
set -euo pipefail

cd "$(dirname "$0")/.."

ROOT_BUDGET=$((8 * 1024))
PAGE_BUDGET=$((24 * 1024))
ALLOWLIST="scripts/docs-identifiers.allow"
PATH_ALLOWLIST="scripts/docs-paths.allow"
DOC_DIR="docs/ai"

fail=0
status() {
	if [ "$1" -gt "$2" ]; then
		printf '  FAIL %-32s %6d bytes (budget %d)\n' "$3" "$1" "$2"
		fail=1
	else
		printf '  ok   %-32s %6d bytes\n' "$3" "$1"
	fi
}

echo "== size budgets =="
status "$(wc -c <AGENTS.md)" "$ROOT_BUDGET" "AGENTS.md"
for page in "$DOC_DIR"/*.md; do
	[ -e "$page" ] || continue
	status "$(wc -c <"$page")" "$PAGE_BUDGET" "$page"
done

echo "== doc map =="
for page in "$DOC_DIR"/*.md; do
	[ -e "$page" ] || continue
	if ! grep -qF "$page" AGENTS.md; then
		echo "  FAIL $page is not linked from AGENTS.md"
		fail=1
	fi
done
for page in $(grep -oE "$DOC_DIR/[A-Za-z0-9_-]+\.md" AGENTS.md | sort -u); do
	[ -f "$page" ] || {
		echo "  FAIL AGENTS.md links missing $page"
		fail=1
	}
done
if [ "$fail" -eq 0 ]; then
	echo "  ok   doc map and $DOC_DIR agree"
fi

echo "== cross links =="
for page in AGENTS.md "$DOC_DIR"/*.md; do
	[ -e "$page" ] || continue
	dir=$(dirname "$page")
	for target in $(grep -oE '\]\([^)]+\.md(#[^)]*)?\)' "$page" |
		sed -e 's/^](//' -e 's/)$//' -e 's/#.*$//'); do
		[ -f "$dir/$target" ] || {
			echo "  FAIL $page links missing $target"
			fail=1
		}
	done
done
if [ "$fail" -eq 0 ]; then
	echo "  ok   every markdown link resolves"
fi

echo "== identifiers =="
words=$(mktemp)
candidates=$(mktemp)
paths=$(mktemp)
trap 'rm -f "$words" "$candidates" "$paths"' EXIT

grep -rhoE '[A-Za-z_][A-Za-z0-9_]*' src --include='*.rs' | sort -u >"$words"

grep -hoE '`[^`]+`' AGENTS.md "$DOC_DIR"/*.md |
	sed -e 's/^`//' -e 's/`$//' -e 's/()$//' -e 's/.*:://' |
	grep -E '^[A-Za-z_][A-Za-z0-9_]*$' |
	awk 'length($0) >= 3' |
	sort -u |
	grep -vxF -f "$ALLOWLIST" - |
	sort -u >"$candidates"

missing=$(comm -23 "$candidates" "$words")
if [ -n "$missing" ]; then
	echo "$missing" | while read -r id; do
		echo "  FAIL '$id' is named in the docs but does not exist in src/"
	done
	fail=1
else
	echo "  ok   $(wc -l <"$candidates") identifiers resolve"
fi

echo "== source paths =="
grep -hoE '`[^`]+`' AGENTS.md "$DOC_DIR"/*.md |
	sed -e 's/^`//' -e 's/`$//' |
	grep -E '^[A-Za-z0-9_.*/-]+$' |
	grep '/' |
	sort -u >"$paths"

path_fail=0
while IFS= read -r token; do
	[ -z "$token" ] && continue
	if grep -qxF -- "$token" "$PATH_ALLOWLIST"; then
		continue
	fi
	case "$token" in
		src/*|docs/*|scripts/*|.githooks/*) path=$token ;;
		app/*|data/*|providers/*|audio/*|lyrics/*|i18n/*|theme/*|support/*|types/*|util/*|domain/*|application/*|infrastructure/*|presentation/*) path=src/$token ;;
		*) continue ;;
	esac
	if [ -e "$path" ] || compgen -G "$path" >/dev/null || { [ "${path%/}" != "$path" ] && [ -d "${path%/}" ]; }; then
		continue
	fi
	echo "  FAIL '$token' points to a missing path ($path)"
	path_fail=1
done <"$paths"
if [ "$path_fail" -eq 0 ]; then
	echo "  ok   $(wc -l <"$paths") source paths resolve"
else
	fail=1
fi

if [ "$fail" -ne 0 ]; then
	echo
	echo "Docs check failed."
	echo "Fix the docs (or add a third-party name to $ALLOWLIST)."
	exit 1
fi
echo
echo "Docs check passed."
