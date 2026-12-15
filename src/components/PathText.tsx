import { splitPaths } from "../lib/paths";
import { FileChip } from "./FileChip";

/** Plain text with every absolute path turned into a file chip. */
export function PathText({ text }: { text: string }) {
  return (
    <>
      {splitPaths(text).map((part, i) => (typeof part === "string" ? <span key={i}>{part}</span> : <FileChip key={i} path={part.path} />))}
    </>
  );
}
