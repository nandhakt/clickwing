#!/bin/bash
# No raw colours or sizes in the app's views (design/replacekit/DESIGN.md, section 1). Values
# come from Tokens.swift (generated) and Metrics.swift (ClickWing's own layout).
# Then: the generated tokens match tokens.json, and the colours have enough contrast.
set -euo pipefail
cd "$(dirname "$0")/.."
bad=0
files=$(find mac/ClickWing -name '*.swift' ! -path '*/Design/Tokens.swift' ! -path '*/Design/Metrics.swift')
check() {  # pattern, why
  local hits
  hits=$(printf '%s\n' "$files" | tr '\n' '\0' | xargs -0 grep -nE "$1" /dev/null || true)
  if [ -n "$hits" ]; then echo "$hits"; echo "^ $2"; bad=1; fi
}
names='red|orange|yellow|green|mint|teal|cyan|blue|indigo|purple|pink|brown|white|gray|black|primary|secondary|accentColor'
check '#[0-9a-fA-F]{6}\b|0x[0-9a-fA-F]{6}\b' "a hex colour"
check 'Color\((red|white|hue|\.sRGB|\.displayP3|nsColor|cgColor)|(NS|CG)Color\(|#colorLiteral' "a raw colour"
check "\bColor\.($names)\b|(foregroundStyle|foregroundColor|fill|stroke|strokeBorder|background|tint)\(\.($names)\b" "a system colour"
check 'NSColor\.[a-z]+Color|NSColor\.(white|black|red|green|blue|gray)\b' "a system colour"
check '\.system\(|\.custom\("|\.font\(\.' "a font that is not a type style"
n='-?[0-9]*[1-9]'
check "\.padding\([^)]*\b$n" "a raw padding"
check "(cornerRadius|spacing|lineWidth|radius|width|height|Width|Height|minLength|size|dx|dy|x|y): *$n" "a raw size"
check "\.(offset|frame|lineSpacing|blur)\([^)]*[ (:]$n" "a raw size"
[ "$bad" = 0 ] && echo "design: no raw colours or sizes in mac/"
scripts/gen-tokens --check && echo "design: the generated tokens match tokens.json" || bad=1
scripts/check-contrast || bad=1
exit "$bad"
