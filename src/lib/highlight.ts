/** Code highlighting: highlight.js core plus only the languages a code block names, each loaded on first use. */
import type { HLJSApi, LanguageFn } from "highlight.js";

type Loader = () => Promise<{ default: LanguageFn }>;
const LOADERS: Record<string, Loader> = {
  bash: () => import("highlight.js/lib/languages/bash"),
  csharp: () => import("highlight.js/lib/languages/csharp"),
  css: () => import("highlight.js/lib/languages/css"),
  diff: () => import("highlight.js/lib/languages/diff"),
  go: () => import("highlight.js/lib/languages/go"),
  ini: () => import("highlight.js/lib/languages/ini"),
  java: () => import("highlight.js/lib/languages/java"),
  javascript: () => import("highlight.js/lib/languages/javascript"),
  json: () => import("highlight.js/lib/languages/json"),
  markdown: () => import("highlight.js/lib/languages/markdown"),
  powershell: () => import("highlight.js/lib/languages/powershell"),
  python: () => import("highlight.js/lib/languages/python"),
  rust: () => import("highlight.js/lib/languages/rust"),
  sql: () => import("highlight.js/lib/languages/sql"),
  typescript: () => import("highlight.js/lib/languages/typescript"),
  xml: () => import("highlight.js/lib/languages/xml"),
  yaml: () => import("highlight.js/lib/languages/yaml"),
};
const ALIASES: Record<string, string> = {
  sh: "bash", shell: "bash", zsh: "bash", console: "bash",
  cs: "csharp", "c#": "csharp",
  js: "javascript", jsx: "javascript", mjs: "javascript",
  ts: "typescript", tsx: "typescript",
  ps: "powershell", ps1: "powershell", pwsh: "powershell",
  py: "python", rs: "rust", yml: "yaml", md: "markdown",
  html: "xml", htm: "xml", svg: "xml",
  toml: "ini", jsonc: "json",
};

/** The highlight.js name for what a fence or file calls a language, or null when there is no loader for it. */
export function languageOf(name: string | null | undefined): string | null {
  if (!name) return null;
  const n = name.toLowerCase();
  const id = ALIASES[n] ?? n;
  return id in LOADERS ? id : null;
}

let core: Promise<HLJSApi> | null = null;
const loaded = new Map<string, Promise<void>>();

/** HTML for `code`, escaped and marked up by highlight.js itself; null when the language is unknown. */
export async function highlight(code: string, name: string | null | undefined): Promise<string | null> {
  const id = languageOf(name);
  if (!id) return null;
  core ??= import("highlight.js/lib/core").then((m) => m.default);
  const hljs = await core;
  if (!loaded.has(id)) loaded.set(id, LOADERS[id]().then((m) => hljs.registerLanguage(id, m.default)));
  await loaded.get(id);
  return hljs.highlight(code, { language: id, ignoreIllegals: true }).value;
}
