import { common } from "@kit.AbilityKit";
import { fileIo as fs } from "@kit.CoreFileKit";
import pasteboard from "@ohos.pasteboard";
import image from "@ohos.multimedia.image";
import util from "@ohos.util";
import { ComponentContent } from "@ohos.arkui.node";
import { UIContext } from "@ohos.arkui.UIContext";
import { ClipboardDriver, ClipboardReply, ExtractedPasteData } from "../core/NshRuntimeTypes";

export { ClipboardReply, ExtractedPasteData };

const STAGED_CLIPBOARD_SUBDIR = "nsh-clipboard-files";
const STAGED_COPY_CHUNK_BYTES = 64 * 1024;
const STAGED_BATCH_TTL_MS = 7 * 24 * 60 * 60 * 1000;
const STAGED_CACHE_MAX_BYTES = 1024 * 1024 * 1024;
const MAX_STAGED_FILE_BYTES = 256 * 1024 * 1024;
const MAX_STAGED_BATCH_BYTES = 512 * 1024 * 1024;
let clipboardStageSeq = 0;
const activeClipboardStageBatches: Set<string> = new Set();

interface StagedClipboardItem {
  index: number;
  uri: string;
  directUrl?: string;
  file?: fs.File;
  name: string;
}

interface CopyFdResult {
  status: "ok" | "cancelled" | "too-large";
  bytes: number;
}

interface BatchMeta {
  path: string;
  mtime: number;
  bytes: number;
}

function sanitizeStagedFilename(uri: string, fallback: string): string {
  const withoutQuery = uri.split(/[?#]/)[0];
  let tail = withoutQuery.split("/").pop() ?? "";
  try {
    tail = decodeURIComponent(tail);
  } catch {}
  tail = tail.replace(/[\x00/\\]/g, "_").trim();
  if (tail.length === 0 || tail === "." || tail === "..") {
    return fallback;
  }
  // Truncate by Unicode code points within a 200-byte UTF-8 budget so astral
  // characters (e.g. emoji) are never split into lone surrogates (#13).
  let truncated = "";
  let bytes = 0;
  for (const ch of tail) {
    const cp = ch.codePointAt(0) ?? 0;
    const width = cp <= 0x7f ? 1 : cp <= 0x7ff ? 2 : cp <= 0xffff ? 3 : 4;
    if (bytes + width > 200) {
      break;
    }
    truncated += ch;
    bytes += width;
  }
  truncated = truncated.trim();
  if (truncated.length === 0 || truncated === "." || truncated === "..") {
    return fallback;
  }
  return truncated;
}

function pathToFileUrl(path: string): string {
  const normalized = path.startsWith("/") ? path : `/${path}`;
  const encoded = normalized
    .split("/")
    .map((segment: string): string => encodeURIComponent(segment))
    .join("/");
  return `file://${encoded}`;
}

function localSandboxFileUrl(
  uri: string,
  cacheDir: string | undefined,
  filesDir: string | undefined,
): string | undefined {
  let rest: string | undefined = undefined;
  if (uri.startsWith("file:///")) {
    rest = uri.slice("file://".length);
  } else if (uri.startsWith("file://localhost/")) {
    rest = uri.slice("file://localhost".length);
  }
  if (rest === undefined) {
    return undefined;
  }
  let decoded = rest.split(/[?#]/)[0];
  try {
    decoded = decodeURIComponent(decoded);
  } catch {
    return undefined;
  }
  const inCache = cacheDir !== undefined && cacheDir.length > 0 && decoded.startsWith(`${cacheDir}/`);
  const inFiles = filesDir !== undefined && filesDir.length > 0 && decoded.startsWith(`${filesDir}/`);
  if (!inCache && !inFiles) {
    return undefined;
  }
  try {
    const stat = fs.statSync(decoded);
    if (stat.isFile() || stat.isDirectory()) {
      return pathToFileUrl(decoded);
    }
  } catch {}
  return undefined;
}

function measureDirBytes(dirPath: string): number {
  let total = 0;
  try {
    const names = fs.listFileSync(dirPath);
    for (let i = 0; i < names.length; i++) {
      const child = `${dirPath}/${names[i]}`;
      try {
        const stat = fs.statSync(child);
        if (stat.isDirectory()) {
          total += measureDirBytes(child);
        } else {
          total += Math.max(0, stat.size);
        }
      } catch {}
    }
  } catch {}
  return total;
}

function removeRecursive(targetPath: string): void {
  try {
    const stat = fs.statSync(targetPath);
    if (stat.isDirectory()) {
      const names = fs.listFileSync(targetPath);
      for (let i = 0; i < names.length; i++) {
        removeRecursive(`${targetPath}/${names[i]}`);
      }
      fs.rmdirSync(targetPath);
    } else {
      fs.unlinkSync(targetPath);
    }
  } catch {}
}

function pruneClipboardStageCache(cacheRoot: string): void {
  try {
    const names = fs.listFileSync(cacheRoot);
    const now = Date.now();
    const kept: BatchMeta[] = [];
    let totalBytes = 0;
    for (let i = 0; i < names.length; i++) {
      const entry = `${cacheRoot}/${names[i]}`;
      if (activeClipboardStageBatches.has(entry)) {
        continue;
      }
      try {
        const stat = fs.statSync(entry);
        const mtimeMs = stat.mtime * 1000;
        if (now - mtimeMs > STAGED_BATCH_TTL_MS) {
          removeRecursive(entry);
          continue;
        }
        const bytes = stat.isDirectory() ? measureDirBytes(entry) : Math.max(0, stat.size);
        totalBytes += bytes;
        kept.push({ path: entry, mtime: mtimeMs, bytes });
      } catch {}
    }
    if (totalBytes > STAGED_CACHE_MAX_BYTES) {
      kept.sort((a: BatchMeta, b: BatchMeta): number => a.mtime - b.mtime);
      for (let i = 0; i < kept.length && totalBytes > STAGED_CACHE_MAX_BYTES; i++) {
        removeRecursive(kept[i].path);
        totalBytes -= kept[i].bytes;
      }
    }
  } catch {}
}

async function copyFdChunked(
  srcFd: number,
  destPath: string,
  maxBytes: number,
  live: () => boolean,
): Promise<CopyFdResult> {
  const dst = fs.openSync(
    destPath,
    fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC,
  );
  let total = 0;
  let exceeded = false;
  let cancelled = false;
  try {
    const buf = new ArrayBuffer(STAGED_COPY_CHUNK_BYTES);
    while (true) {
      if (!live()) {
        cancelled = true;
        return { status: "cancelled", bytes: total };
      }
      const n = await fs.read(srcFd, buf, { offset: total, length: STAGED_COPY_CHUNK_BYTES });
      if (n <= 0) {
        return { status: "ok", bytes: total };
      }
      if (total + n > maxBytes) {
        exceeded = true;
        return { status: "too-large", bytes: total };
      }
      let written = 0;
      while (written < n) {
        const chunk = written === 0 ? buf : buf.slice(written, n);
        const w = await fs.write(dst.fd, chunk, { length: n - written });
        if (w <= 0) {
          throw new Error("short write staging clipboard file");
        }
        written += w;
      }
      total += n;
    }
  } finally {
    try {
      fs.closeSync(dst);
    } catch {}
    if (exceeded || cancelled) {
      try {
        fs.unlinkSync(destPath);
      } catch {}
    }
  }
}

interface PastedFileDescriptor {
  name: string;
  mime: string;
  size: number;
  fd?: number;
  tooLarge?: boolean;
  data?: string;
}

interface OpenPastedUrisPayload {
  text?: string;
  html?: string | null;
  uris?: string[];
  maxBytes?: number | null;
  image?: string | null;
  tooLarge?: number | null;
}

/** PixelMap PNG encoding budget (applies only to rasterized clipboard images). */
const MAX_IMAGE_BYTES = 48 * 1024 * 1024;

export function closePastedFilesFds(pastedFiles?: string | null): void {
  if (!pastedFiles) {
    return;
  }
  try {
    const items = JSON.parse(pastedFiles) as PastedFileDescriptor[];
    if (!Array.isArray(items)) {
      return;
    }
    const seen = new Set<number>();
    for (const item of items) {
      if (
        item &&
        typeof item.fd === "number" &&
        Number.isInteger(item.fd) &&
        item.fd >= 0 &&
        !seen.has(item.fd)
      ) {
        seen.add(item.fd);
        try {
          fs.closeSync(item.fd);
        } catch {}
      }
    }
  } catch {}
}

async function readPastedFileUri(
  uri: string,
  maxBytes: number | undefined,
  index: number,
): Promise<PastedFileDescriptor | undefined> {
  let handle: fs.File | undefined = undefined;
  try {
    handle = await fs.open(uri, fs.OpenMode.READ_ONLY | fs.OpenMode.NONBLOCK);
    const rawTail = (uri.split(/[?#]/)[0].split("/").pop() ?? `file_${index}`).trim();
    let name = rawTail.length > 0 ? rawTail : `file_${index}`;
    try {
      name = decodeURIComponent(name);
    } catch {}
    const stat = await fs.stat(handle.fd);
    if (!stat.isFile()) {
      return undefined;
    }
    const size = Math.max(0, stat.size);
    if (maxBytes !== undefined && maxBytes >= 0 && size > maxBytes) {
      return { name, mime: "", size, tooLarge: true };
    }
    const dupFile = fs.dup(handle.fd);
    return { name, mime: "", size, fd: dupFile.fd };
  } catch {
    return undefined;
  } finally {
    if (handle !== undefined) {
      try {
        await fs.close(handle);
      } catch {}
    }
  }
}

class PasteCancelledError extends Error {
  constructor() {
    super("paste cancelled");
  }
}

async function readRecordMimeText(
  record: pasteboard.PasteDataRecord,
  mimeType: string,
): Promise<string | undefined> {
  try {
    const valid = record.getValidTypes([mimeType]);
    if (!valid.includes(mimeType)) {
      return undefined;
    }
    const value = await record.getData(mimeType);
    return typeof value === "string" && value.length > 0 ? value : undefined;
  } catch {
    return undefined;
  }
}

export async function extractPasteData(
  data: pasteboard.PasteData,
  maxBytes?: number,
): Promise<ExtractedPasteData> {
  const imageLimit =
    maxBytes !== undefined && maxBytes >= 0
      ? Math.min(maxBytes, MAX_IMAGE_BYTES)
      : MAX_IMAGE_BYTES;
  let text = "";
  let html: string | undefined;
  const uris: string[] = [];
  const pastedFileItems: PastedFileDescriptor[] = [];
  try {
    const count = data.getRecordCount();
    for (let i = 0; i < count; i++) {
      const record = data.getRecord(i);
      if (record.uri && record.uri.startsWith("file:")) {
        uris.push(record.uri);
        const item = await readPastedFileUri(record.uri, maxBytes, i);
        if (item !== undefined) {
          pastedFileItems.push(item);
        }
        // Keep file records as files rather than coercing them into pasted field text (#4638).
        continue;
      }
      if (text.length === 0) {
        if (record.plainText && record.plainText.length > 0) {
          text = record.plainText;
        } else {
          const fallbackText = await readRecordMimeText(record, pasteboard.MIMETYPE_TEXT_PLAIN);
          if (fallbackText !== undefined) {
            text = fallbackText;
          }
        }
      }
      if (!html) {
        if (record.htmlText && record.htmlText.length > 0) {
          html = record.htmlText;
        } else {
          // Multi-MIME records created with `pasteboard.createData(Record)` expose
          // non-default representations (such as HTML alongside plain text) only
          // through `PasteDataRecord.getData(mimeType)`.
          html = await readRecordMimeText(record, pasteboard.MIMETYPE_TEXT_HTML);
        }
      }
    }
  } catch {}
  if (uris.length === 0 && text.length === 0) {
    try {
      text = data.getPrimaryText() ?? "";
    } catch {}
  }
  if (uris.length === 0 && !html) {
    try {
      const primaryHtml = data.getPrimaryHtml();
      if (primaryHtml && primaryHtml.length > 0) {
        html = primaryHtml;
      }
    } catch {}
  }
  const files = uris.length > 0 ? uris.join("\n") : undefined;
  const pastedFiles = pastedFileItems.length > 0 ? JSON.stringify(pastedFileItems) : undefined;
  let imgUri: string | undefined;
  let tooLarge: number | undefined;
  try {
    const pixels = data.getPrimaryPixelMap();
    if (pixels) {
      const packer = image.createImagePacker();
      try {
        const bytes = await packer.packing(pixels, { format: "image/png", quality: 100 });
        if (bytes.byteLength > 0) {
          if (bytes.byteLength <= imageLimit) {
            imgUri = `data:image/png;base64,${new util.Base64Helper().encodeToStringSync(new Uint8Array(bytes))}`;
          } else {
            tooLarge = bytes.byteLength;
          }
        }
      } finally {
        packer.release();
        pixels.release();
      }
    }
  } catch {}
  return { text, html, files, pastedFiles, image: imgUri, tooLarge };
}
class PasteRequest {
  constructor(read: () => void) {
    this.read = read;
  }
  read: () => void;
}
@Builder
function pastePrompt(request: PasteRequest) {
  Column({ space: 16 }) {
    Text("Paste from clipboard").fontSize(20)
    PasteButton({
      icon: PasteIconStyle.LINES,
      text: PasteDescription.PASTE,
      buttonType: ButtonType.Capsule,
    })
      .onClick((_event: ClickEvent, result: PasteButtonOnClickResult) => {
        if (result === PasteButtonOnClickResult.SUCCESS) {
          request.read();
        }
      })
  }
  .padding(24)
  .backgroundColor($r("sys.color.ohos_id_color_dialog_bg"))
  .borderRadius(24);
}
export class NativeClipboard implements ClipboardDriver {
  private readonly ui: UIContext;
  private prompt?: ComponentContent<PasteRequest>;
  private dismiss?: () => void;
  private reading?: number;
  private reads: Promise<void> = Promise.resolve();
  private closed: boolean = false;
  constructor(ui: UIContext) {
    this.ui = ui;
  }
  private async read(): Promise<pasteboard.PasteData> {
    const board = pasteboard.getSystemPasteboard();
    try {
      const data = await board.getData();
      if (data.getRecordCount() > 0 || !board.hasDataSync()) {
        return data;
      }
      throw new Error("clipboard access requires the paste action");
    } catch {
      if (this.closed) {
        throw new Error("clipboard owner is closed");
      }
      // The security component grants this user action clipboard access without
      // a restricted READ_PASTEBOARD permission in the embedding application.
      return new Promise<pasteboard.PasteData>((resolve, reject) => {
        let settled = false;
        const finish = (): void => {
          const prompt = this.prompt;
          this.prompt = undefined;
          this.dismiss = undefined;
          if (prompt) {
            this.ui
              .getPromptAction()
              .closeCustomDialog(prompt)
              .finally(() => prompt.dispose());
          }
        };
        this.dismiss = (): void => {
          if (!settled) {
            settled = true;
            reject(new PasteCancelledError());
            finish();
          }
        };
        const request = new PasteRequest(() => {
          if (settled) {
            return;
          }
          // Start the read inside the granted security-component callback.
          const result = board.getData();
          settled = true;
          result.then(resolve, reject).finally(finish);
        });
        this.prompt = new ComponentContent<PasteRequest>(
          this.ui,
          wrapBuilder(pastePrompt),
          request,
        );
        this.ui
          .getPromptAction()
          .openCustomDialog(this.prompt, {
            autoCancel: true,
            onWillDismiss: () => this.dismiss?.(),
          })
          .catch((error: Error) => {
            if (!settled) {
              settled = true;
              reject(error);
              finish();
            }
          });
      });
    }
  }
  async execute(
    key: number,
    op: string,
    live: () => boolean,
    maxBytes?: number,
  ): Promise<ClipboardReply> {
    if (this.closed) {
      throw new Error("clipboard owner is closed");
    }
    const board = pasteboard.getSystemPasteboard();
    const type =
      op === "clipboard-image"
        ? pasteboard.MIMETYPE_PIXELMAP
        : op === "clipboard-files"
          ? pasteboard.MIMETYPE_TEXT_URI
          : pasteboard.MIMETYPE_TEXT_PLAIN;
    const has = op === "clipboard-paste" ? board.hasDataSync() : board.hasDataType(type);
    if (!has) {
      return { has: false };
    }
    let reply: ClipboardReply = { has: false };
    let failure: Error | undefined;
    // One visible paste prompt per window; a second request waits its turn.
    const work = this.reads.then(async () => {
      try {
        if (this.closed || !live()) {
          throw new Error("clipboard request cancelled");
        }
        this.reading = key;
        const data = await this.read();
        if (op === "clipboard-paste") {
          const rich = await extractPasteData(data, maxBytes);
          if (this.closed || !live()) {
            closePastedFilesFds(rich.pastedFiles);
            throw new Error("clipboard request cancelled");
          }
          reply = {
            has:
              rich.text.length > 0 ||
              rich.html !== undefined ||
              rich.files !== undefined ||
              rich.pastedFiles !== undefined ||
              rich.image !== undefined ||
              rich.tooLarge !== undefined,
            text: rich.text,
            html: rich.html,
            files: rich.files,
            pastedFiles: rich.pastedFiles,
            uri: rich.image,
            tooLarge: rich.tooLarge,
          };
        } else if (op === "clipboard-read") {
          reply = { has: data.hasType(type), text: data.getPrimaryText() ?? "" };
        } else if (op === "clipboard-files") {
          const rawUris: string[] = [];
          for (let i = 0; i < data.getRecordCount(); i++) {
            const uri = data.getRecord(i).uri;
            if (uri?.startsWith("file:")) {
              rawUris.push(uri);
            }
          }
          reply = await this.stageUris(rawUris, live);
        } else {
          const pixels = data.getPrimaryPixelMap();
          if (!pixels) {
            reply = { has: false };
            return;
          }
          const packer = image.createImagePacker();
          try {
            const info = await pixels.getImageInfo();
            const bytes = await packer.packing(pixels, { format: "image/png", quality: 100 });
            reply =
              bytes.byteLength > MAX_IMAGE_BYTES
                ? { has: true, tooLarge: bytes.byteLength }
                : {
                    has: true,
                    uri: `data:image/png;base64,${new util.Base64Helper().encodeToStringSync(new Uint8Array(bytes))}`,
                    width: info.size.width,
                    height: info.size.height,
                  };
          } finally {
            packer.release();
            pixels.release();
          }
        }
      } catch (error) {
        if (error instanceof PasteCancelledError) {
          reply = { has: false, denied: true };
        } else {
          failure = new Error(String(error));
        }
      } finally {
        this.reading = undefined;
      }
    });
    this.reads = work;
    await work;
    if (failure) {
      throw failure;
    }
    return reply;
  }
  async openPastedUris(payloadJson: string, live: () => boolean): Promise<ClipboardReply> {
    if (this.closed) {
      throw new Error("clipboard owner is closed");
    }
    let payload: OpenPastedUrisPayload = {};
    try {
      payload = JSON.parse(payloadJson) as OpenPastedUrisPayload;
    } catch {}
    const text = typeof payload.text === "string" ? payload.text : "";
    const html =
      typeof payload.html === "string" && payload.html.length > 0 ? payload.html : undefined;
    const uris: string[] = [];
    if (Array.isArray(payload.uris)) {
      for (const u of payload.uris) {
        if (typeof u === "string" && u.length > 0) {
          uris.push(u);
        }
      }
    }
    const maxBytes =
      typeof payload.maxBytes === "number" &&
      Number.isFinite(payload.maxBytes) &&
      payload.maxBytes >= 0
        ? payload.maxBytes
        : undefined;
    const imgUri =
      typeof payload.image === "string" && payload.image.length > 0 ? payload.image : undefined;
    const tooLarge =
      typeof payload.tooLarge === "number" &&
      Number.isFinite(payload.tooLarge) &&
      payload.tooLarge > 0
        ? payload.tooLarge
        : undefined;
    const pastedFileItems: PastedFileDescriptor[] = [];
    for (let i = 0; i < uris.length; i++) {
      if (this.closed || !live()) {
        closePastedFilesFds(
          pastedFileItems.length > 0 ? JSON.stringify(pastedFileItems) : undefined,
        );
        throw new Error("clipboard request cancelled");
      }
      const uri = uris[i];
      if (uri.startsWith("file:")) {
        const item = await readPastedFileUri(uri, maxBytes, i);
        if (item !== undefined) {
          pastedFileItems.push(item);
        }
      }
    }
    const pastedFiles = pastedFileItems.length > 0 ? JSON.stringify(pastedFileItems) : undefined;
    if (this.closed || !live()) {
      closePastedFilesFds(pastedFiles);
      throw new Error("clipboard request cancelled");
    }
    const files = uris.length > 0 ? uris.join("\n") : undefined;
    return {
      has:
        text.length > 0 ||
        html !== undefined ||
        files !== undefined ||
        pastedFiles !== undefined ||
        imgUri !== undefined ||
        tooLarge !== undefined,
      text,
      html,
      files,
      pastedFiles,
      uri: imgUri,
      tooLarge,
    };
  }
  async stageUris(uris: string[], live: () => boolean): Promise<ClipboardReply> {
    if (this.closed || !live()) {
      throw new Error("clipboard request cancelled");
    }
    if (uris.length === 0) {
      return { has: false };
    }
    const hostContext = this.ui.getHostContext() as common.UIAbilityContext | undefined;
    const cacheDir = hostContext?.cacheDir;
    const filesDir = hostContext?.filesDir;
    const items: StagedClipboardItem[] = [];
    let needsStaging = false;
    let batchDir: string | undefined = undefined;
    let committed = false;

    try {
      // Open external UDMF URIs synchronously while temporary pasteboard / PasteButton
      // read grants are still valid (#8918).
      for (let i = 0; i < uris.length; i++) {
        const uri = uris[i];
        if (!uri.startsWith("file:")) {
          continue;
        }
        const direct = localSandboxFileUrl(uri, cacheDir, filesDir);
        if (direct !== undefined) {
          items.push({ index: i, uri, directUrl: direct, name: "" });
          continue;
        }
        try {
          const file = fs.openSync(uri, fs.OpenMode.READ_ONLY);
          const name = sanitizeStagedFilename(uri, `file_${i}`);
          items.push({ index: i, uri, file, name });
          needsStaging = true;
        } catch (error) {
          const msg = String(error);
          if (msg.includes("EISDIR") || msg.includes("13900019")) {
            console.warn(`[NSH] skipping non-regular file or folder on clipboard: ${uri}`);
          } else {
            console.warn(`[NSH] clipboard file open failed: ${msg}`);
          }
        }
      }

      if (needsStaging) {
        if (!cacheDir || cacheDir.length === 0) {
          throw new Error("clipboard staging cache directory unavailable");
        }
        const cacheRoot = `${cacheDir}/${STAGED_CLIPBOARD_SUBDIR}`;
        batchDir = `${cacheRoot}/batch-${Date.now()}-${++clipboardStageSeq}`;
        activeClipboardStageBatches.add(batchDir);
        pruneClipboardStageCache(cacheRoot);
        fs.mkdirSync(batchDir, true);
      }

      const fileUrls: string[] = [];
      let remainingBatchBytes = MAX_STAGED_BATCH_BYTES;
      for (let i = 0; i < items.length; i++) {
        if (this.closed || !live()) {
          throw new Error("clipboard request cancelled");
        }
        const item = items[i];
        if (item.directUrl !== undefined) {
          fileUrls.push(item.directUrl);
          continue;
        }
        const srcFile = item.file;
        if (srcFile === undefined || batchDir === undefined) {
          continue;
        }
        let isRegular = false;
        let fileSize = 0;
        try {
          const stat = await fs.stat(srcFile.fd);
          isRegular = stat.isFile();
          fileSize = Math.max(0, stat.size);
        } catch {}
        if (!isRegular) {
          console.warn(`[NSH] skipping non-regular file or folder on clipboard: ${item.uri}`);
          item.file = undefined;
          try {
            fs.closeSync(srcFile);
          } catch {}
          continue;
        }
        const budget = Math.min(MAX_STAGED_FILE_BYTES, remainingBatchBytes);
        if (budget <= 0 || fileSize > budget) {
          console.warn(
            `[NSH] skipping oversized clipboard file (${fileSize} bytes > ${budget} byte limit): ${item.uri}`,
          );
          item.file = undefined;
          try {
            fs.closeSync(srcFile);
          } catch {}
          continue;
        }
        const itemDir = `${batchDir}/${item.index}`;
        const destPath = `${itemDir}/${item.name}`;
        fs.mkdirSync(itemDir, true);
        const result = await copyFdChunked(
          srcFile.fd,
          destPath,
          budget,
          (): boolean => !this.closed && live(),
        );
        item.file = undefined;
        try {
          fs.closeSync(srcFile);
        } catch {}
        if (result.status === "cancelled") {
          throw new Error("clipboard request cancelled");
        }
        if (result.status === "too-large") {
          console.warn(
            `[NSH] skipping oversized clipboard file (exceeded ${budget} byte limit): ${item.uri}`,
          );
          removeRecursive(itemDir);
          continue;
        }
        remainingBatchBytes = Math.max(0, remainingBatchBytes - result.bytes);
        fileUrls.push(pathToFileUrl(destPath));
      }

      committed = true;
      return {
        has: fileUrls.length > 0,
        files: fileUrls.length > 0 ? fileUrls.join("\n") : undefined,
      };
    } finally {
      for (let i = 0; i < items.length; i++) {
        const f = items[i].file;
        if (f !== undefined) {
          items[i].file = undefined;
          try {
            fs.closeSync(f);
          } catch {}
        }
      }
      if (!committed && batchDir !== undefined) {
        removeRecursive(batchDir);
      }
      if (batchDir !== undefined) {
        activeClipboardStageBatches.delete(batchDir);
      }
    }
  }
  closePastedFiles(pastedFiles?: string): void {
    closePastedFilesFds(pastedFiles);
  }
  cancel(key: number): void {
    if (this.reading === key) {
      this.dismiss?.();
    }
  }
  close(): void {
    this.closed = true;
    this.dismiss?.();
  }
}
