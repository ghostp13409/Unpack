import { isValidElement, type MouseEvent, type ReactNode } from "react";
import ReactMarkdown, { defaultUrlTransform, type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import * as api from "../lib/api";
import { findPaths, isAbsPath } from "../lib/paths";
import { useRecord } from "../store/useRecord";
import { CodeBlock } from "./CodeBlock";
import { FileChip } from "./FileChip";

interface MdNode {
  type: string;
  value?: string;
  children?: MdNode[];
  data?: Record<string, unknown>;
}

const pathNode = (path: string): MdNode => ({
  type: "filePath",
  data: { hName: "span", hProperties: { dataPath: path } },
  children: [{ type: "text", value: path }],
});

/** Turns absolute paths in text and in inline code into file chips. */
function remarkPaths() {
  const walk = (node: MdNode) => {
    if (!node.children) return;
    const out: MdNode[] = [];
    for (const child of node.children) {
      if (child.type === "text" && child.value) {
        let at = 0;
        for (const p of findPaths(child.value)) {
          if (p.start > at) out.push({ type: "text", value: child.value.slice(at, p.start) });
          out.push(pathNode(p.path));
          at = p.end;
        }
        if (at < child.value.length) out.push(at === 0 ? child : { type: "text", value: child.value.slice(at) });
      } else if (child.type === "inlineCode" && child.value && isAbsPath(child.value.trim()) && findPaths(child.value).length === 1) {
        out.push(pathNode(child.value.trim()));
      } else {
        if (child.type !== "link" && child.type !== "code") walk(child);
        out.push(child);
      }
    }
    node.children = out;
  };
  return (tree: MdNode) => walk(tree);
}

const urlTransform = (url: string) => (isAbsPath(url) ? url : defaultUrlTransform(url));

function joinPath(dir: string, rel: string): string {
  const sep = dir.includes("\\") && !dir.includes("/") ? "\\" : "/";
  const parts = dir.split(/[\\/]/);
  for (const p of rel.split(/[\\/]/)) {
    if (p === "..") parts.pop();
    else if (p && p !== ".") parts.push(p);
  }
  return parts.join(sep);
}

function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) return textOf(node.props.children);
  return "";
}

/**
 * Rendered markdown for answers and files: tables, code blocks with Copy, and file
 * chips. Links open in the system browser; paths open in the file panel. Raw HTML
 * in the text is shown as text, never rendered.
 */
export function Markdown({ text, baseDir, plainPaths }: { text: string; baseDir?: string; /** Show paths as written, not as file chips. */ plainPaths?: boolean }) {
  const openFile = useRecord((s) => s.openFile);

  const components: Components = {
    pre({ children }) {
      const code = isValidElement<{ className?: string; children?: ReactNode }>(children) ? children : null;
      const lang = /language-([\w#+-]+)/.exec(code?.props.className ?? "")?.[1] ?? null;
      return <CodeBlock code={textOf(code?.props.children ?? children).replace(/\n$/, "")} language={lang} />;
    },
    span({ node: _node, ...props }) {
      const path = (props as Record<string, unknown>)["data-path"];
      if (typeof path === "string") return <FileChip path={path} />;
      return <span {...props} />;
    },
    a({ node: _node, href, children, ...props }) {
      const target = href ?? "";
      const local = isAbsPath(target) ? target : baseDir && target && !/^[a-z][\w+.-]*:|^#/i.test(target) ? joinPath(baseDir, decodeURI(target)) : null;
      const go = (e: MouseEvent) => {
        e.preventDefault();
        if (local) void openFile(local);
        else if (/^(https?|mailto):/i.test(target)) void api.openUrl(target).catch(() => undefined);
      };
      return (
        <a {...props} href={target} onClick={go} onAuxClick={go} title={local ?? target}>
          {children}
        </a>
      );
    },
    table({ node: _node, ...props }) {
      return (
        <div className="md-table">
          <table {...props} />
        </div>
      );
    },
    img({ src, alt }) {
      if (typeof src === "string" && src.startsWith("data:image/")) return <img src={src} alt={alt ?? ""} />;
      return <span className="md-img">{alt || "Image"}</span>;
    },
  };

  return (
    <div className="md">
      <ReactMarkdown remarkPlugins={plainPaths ? [remarkGfm] : [remarkGfm, remarkPaths]} components={components} urlTransform={urlTransform}>
        {text}
      </ReactMarkdown>
    </div>
  );
}
