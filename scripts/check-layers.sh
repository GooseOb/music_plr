#!/usr/bin/env bash
# Enforce the layered import rules described in docs/ai/layers.md.
# Runs without a Rust toolchain so it can gate doc-only changes too.
set -euo pipefail

cd "$(dirname "$0")/.."

fail=0

# Join multiline `use`/`pub use` blocks so grouped imports are checked as a
# single logical line instead of evading a per-line grep.
use_lines() {
	awk '
	function flush() { if (collecting) { print line; collecting = 0; line = "" } }
	/^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?use[[:space:]]/ { flush(); collecting = 1; line = $0; if ($0 ~ /;/) flush(); next }
	collecting { line = line " " $0; if ($0 ~ /;/) flush(); next }
	{ flush(); print }
	END { flush() }
	' "$1"
}

# Lines that are only documentation do not create a dependency.
code_lines() {
	use_lines "$1" | grep -nE "$2" | grep -vE '^[0-9]+:[[:space:]]*//' || true
}

check_dir() {
	local dir=$1 label=$2 pattern=$3
	[ -d "$dir" ] || return 0
	local found=0
	while IFS= read -r file; do
		while IFS= read -r hit; do
			[ -z "$hit" ] && continue
			if [ "$found" -eq 0 ]; then
				echo "  FAIL $label imports a layer it may not depend on:"
				found=1
			fi
			echo "       $file:$hit"
			fail=1
		done < <(code_lines "$file" "$pattern")
	done < <(find "$dir" -name '*.rs' -print | sort)
	if [ "$found" -eq 0 ]; then
		echo "  ok   $label"
	fi
}

# Portable word boundary: BSD grep (macOS) does not support the GNU `\b`.
word='(^|[^A-Za-z0-9_])'
# Crates that perform IO, spawn processes, own a runtime or render widgets. The
# pure layers may use std, serde and pure helpers only.
banned_crates='(tokio|reqwest|ureq|rodio|symphonia|cpal|directories|rfd|souvlaki|tracing|innertube|rsoundcloud|opensubsonic|musicbrainz_rs|bandcamp)'
impure="${word}iced::|${word}std::(fs|process|net|thread|env|time)::|${word}std::sync::(mpsc|Mutex|RwLock|OnceLock|Once|atomic)::|${word}${banned_crates}::"

# Presentation-owned names are also reachable through the crate-root
# re-exports (`crate::Message`, `use crate::{MusicPlayer, ...}`), so the import
# text alone is not enough to keep the inner layers out of the UI.
presentation_root='crate::(Message|BackendResult|MusicPlayer|TEXT_SIZE_MD|icons)([^A-Za-z0-9_]|$)|[{,][[:space:]]*(Message|BackendResult|MusicPlayer|TEXT_SIZE_MD|icons)[[:space:]]*[,}]'
# Infrastructure names re-exported at the crate root that a pure layer must not
# reach through the alias instead of the real module path.
infrastructure_root='crate::(data_path|media_controls|net|deps|load_state)([^A-Za-z0-9_]|$)|[{,][[:space:]]*(data_path|media_controls|net|deps|load_state)[[:space:]]*[,}]'

# The domain owns the business rules and may use only std, serde, other domain
# modules and the pure helpers in util. IO, UI and process state stay outside.
check_dir src/domain domain \
	"crate::(application|infrastructure|presentation|app)([^A-Za-z0-9_]|$)|${word}(application|infrastructure|presentation)::|${impure}|${presentation_root}|${infrastructure_root}"

# The application layer holds ports and shared use-case vocabulary. It never
# imports infrastructure or presentation, and it does not build widgets.
check_dir src/application application \
	"crate::(infrastructure|presentation|app)([^A-Za-z0-9_]|$)|${word}(infrastructure|presentation)::|${impure}|${presentation_root}|${infrastructure_root}"

# Infrastructure implements ports and owns every external effect. It never
# reaches back into presentation or the root UI state.
check_dir src/infrastructure infrastructure \
	"crate::(presentation|app)([^A-Za-z0-9_]|$)|${word}presentation::|iced::|${presentation_root}"

# Presentation is the outermost layer: the iced UI, the Elm update loop and the
# composition root. It may use every layer below it, but the old `app` facade
# must not come back.
check_dir src/presentation presentation \
	'crate::app([^A-Za-z0-9_]|$)|(^|[^A-Za-z0-9_])app::'

# util is a pure shared kernel: it may not depend on a layer (tests included).
check_dir src/util util \
	"crate::(domain|application|infrastructure|presentation|app)([^A-Za-z0-9_]|$)|${word}(domain|application|infrastructure|presentation)::|${impure}"

if [ "$fail" -ne 0 ]; then
	echo
	echo "Layer check failed. Move the rule into the domain or call a port instead."
	exit 1
fi
