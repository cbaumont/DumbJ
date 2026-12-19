#!/usr/bin/env bash
# Writes THIRD_PARTY_LICENSES: the licences of the Rust crates in the app's dependency
# tree (cargo about), then the bundled fonts, icons, theme and keymaps.
# Needs `cargo install --locked cargo-about`.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
out=THIRD_PARTY_LICENSES

section() {
    printf '\n================================================================================\n%s\n================================================================================\n\n' "$1"
}

{
    cargo about generate --locked --fail -c packaging/about.toml -m crates/dumbj-app/Cargo.toml packaging/about.hbs
    section "Bundled assets"
    cat assets/NOTICE
    section "JetBrains Mono: assets/fonts/jetbrains-mono/OFL.txt"
    cat assets/fonts/jetbrains-mono/OFL.txt
    section "Lucide: assets/icons/lucide/LICENSE"
    cat assets/icons/lucide/LICENSE
    section "Catppuccin palette: themes/catppuccin/LICENSE"
    cat themes/catppuccin/LICENSE
    section "Keymaps: keymaps/NOTICE"
    cat keymaps/NOTICE
    section "Keymaps: keymaps/LICENSE-APACHE-2.0"
    cat keymaps/LICENSE-APACHE-2.0
} | sed 's/[[:space:]]*$//' | cat -s >"$out"
echo "wrote $out"
