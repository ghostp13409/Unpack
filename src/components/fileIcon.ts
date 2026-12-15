import { File, FileAudio, FileCode, FileImage, FileSpreadsheet, FileText, FileVideo, Folder, Globe, Table } from "lucide-react";
import { baseName } from "../lib/paths";

const CODE = new Set(["ts", "tsx", "js", "jsx", "py", "rs", "cs", "go", "java", "json", "yaml", "yml", "sql", "sh", "ps1", "css", "toml", "xml"]);

/** `isDir` when it is known; a name with no dot is otherwise guessed to be a folder (the panel finds out when it opens). */
export function iconFor(path: string, isDir?: boolean) {
  const name = baseName(path).toLowerCase();
  if (isDir === true) return Folder;
  if (!name.includes(".")) return isDir === false ? File : Folder;
  const ext = name.split(".").pop()!;
  if (ext === "csv" || ext === "tsv") return Table;
  if (["mp4", "mov", "webm", "mkv", "avi", "m4v"].includes(ext)) return FileVideo;
  if (["mp3", "wav", "m4a", "ogg", "flac", "aac"].includes(ext)) return FileAudio;
  if (ext === "pdf") return FileText;
  if (ext === "md" || ext === "txt" || ext === "log") return FileText;
  if (ext === "html" || ext === "htm") return Globe;
  if (["png", "jpg", "jpeg", "gif", "svg", "webp"].includes(ext)) return FileImage;
  if (["xlsx", "xls"].includes(ext)) return FileSpreadsheet;
  if (CODE.has(ext)) return FileCode;
  return File;
}
