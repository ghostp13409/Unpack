import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";
import { highlight } from "../lib/highlight";

/** A code block with its language and a Copy button; highlighted once its language has loaded. */
export function CodeBlock({ code, language, bare }: { code: string; language: string | null; bare?: boolean }) {
  const [html, setHtml] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let live = true;
    highlight(code, language)
      .then((h) => live && setHtml(h))
      .catch(() => live && setHtml(null));
    return () => {
      live = false;
    };
  }, [code, language]);

  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(t);
  }, [copied]);

  const copy = () => {
    void navigator.clipboard?.writeText(code).then(() => setCopied(true));
  };

  return (
    <div className={`codeblock ${bare ? "bare" : ""}`}>
      {!bare && (
        <div className="codeblock-head">
          <span>{language ?? "Text"}</span>
          <button className="codeblock-copy" onClick={copy} aria-label="Copy code">
            {copied ? <Check size={13} /> : <Copy size={13} />}
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
      )}
      <pre>
        {/* highlight.js escapes the code itself; nothing else is rendered as HTML. */}
        {html !== null ? <code className="hljs" dangerouslySetInnerHTML={{ __html: html }} /> : <code className="hljs">{code}</code>}
      </pre>
    </div>
  );
}
