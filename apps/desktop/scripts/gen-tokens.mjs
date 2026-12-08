// Writes docs/charte/tokens.css from docs/charte/tokens.json, the charter's source of values:
// the colors and shadows for each theme, then spacing, radii, sizes and fonts, then the type
// styles as classes. `--check` only says whether the file is up to date (exit code 1 if not).
//
//     node scripts/gen-tokens.mjs [--check]
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const charter = join(here, "..", "..", "..", "docs", "charte");
const source = join(charter, "tokens.json");
const target = join(charter, "tokens.css");
const tokens = JSON.parse(readFileSync(source, "utf8"));

/** `{run}` (a reference to another token) → `var(--run)`. */
const css = (value) => String(value).replace(/\{([a-z0-9-]+)\}/g, "var(--$1)");

function theme(selector, id) {
  const lines = [...tokens.color.tokens, ...tokens.shadow.tokens].map(
    (token) => `  --${token.name}: ${css(token.value[id])};`,
  );
  return `${selector} {\n${lines.join("\n")}\n}`;
}

function scales() {
  const lines = [...tokens.spacing.tokens, ...tokens.radius.tokens, ...tokens.size.tokens].map(
    (token) => `  --${token.name}: ${css(token.value)};`,
  );
  for (const [name, family] of Object.entries(tokens.type.families)) lines.push(`  --font-${name}: ${family};`);
  return `:root {\n${lines.join("\n")}\n}`;
}

function typeStyles() {
  return tokens.type.groups.flatMap((group) =>
    group.styles.map((style) => {
      const parts = [
        `font-family: var(--font-${group.family});`,
        `font-size: ${style.fontSize};`,
        `line-height: ${style.lineHeight};`,
        `font-weight: ${style.fontWeight};`,
      ];
      if (style.letterSpacing) parts.push(`letter-spacing: ${style.letterSpacing};`);
      return `.${style.name} { ${parts.join(" ")} }`;
    }),
  );
}

const output = [
  "/* Charte Mirador — generated from tokens.json */",
  theme(':root, [data-theme="light"]', "light"),
  theme('[data-theme="dark"]', "dark"),
  scales(),
  ...typeStyles(),
  "",
].join("\n");

if (process.argv.includes("--check")) {
  const current = readFileSync(target, "utf8");
  if (current !== output) {
    console.error("docs/charte/tokens.css is behind docs/charte/tokens.json: run `npm run tokens`.");
    process.exit(1);
  }
} else {
  writeFileSync(target, output);
}
