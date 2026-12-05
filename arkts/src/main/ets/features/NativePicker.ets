import { common } from "@kit.AbilityKit";
import { fileIo as fs, fileUri, picker } from "@kit.CoreFileKit";
import { photoAccessHelper } from "@kit.MediaLibraryKit";
import { PickedDescriptor, PickerDriver } from "../core/NshRuntimeTypes";

export { PickedDescriptor };

function deliverPickedUris(
  uris: Array<string>,
  limit: number,
  prefix: string,
  isClosed: () => boolean,
  deliver: (files: PickedDescriptor[]) => void,
): void {
  if (isClosed()) {
    return;
  }
  const handles: fs.File[] = [];
  const files: PickedDescriptor[] = [];
  try {
    for (let i = 0; i < uris.length && i < limit; i++) {
      try {
        const file = fs.openSync(uris[i], fs.OpenMode.READ_ONLY);
        handles.push(file);
        const rawName = uris[i].split("/").pop() ?? `${prefix}_${i}`;
        let name = rawName;
        try {
          name = decodeURIComponent(rawName);
        } catch {}
        files.push({ fd: file.fd, name });
      } catch (error) {
        console.warn(`NSH picked ${prefix}: ${String(error)}`);
      }
    }
    // Rust retains independent descriptors synchronously; bytes are read on its worker.
    if (!isClosed()) {
      deliver(files);
    }
  } finally {
    for (const file of handles) {
      try {
        fs.closeSync(file);
      } catch {}
    }
  }
}

export function pickImages(
  limit: number,
  isClosed: () => boolean,
  deliver: (files: PickedDescriptor[]) => void,
): void {
  try {
    const photoPicker = new photoAccessHelper.PhotoViewPicker();
    const options = new photoAccessHelper.PhotoSelectOptions();
    options.MIMEType = photoAccessHelper.PhotoViewMIMETypes.IMAGE_TYPE;
    options.maxSelectNumber = limit;
    photoPicker
      .select(options)
      .then((result: photoAccessHelper.PhotoSelectResult): void => {
        if (!isClosed()) {
          deliverPickedUris(result?.photoUris ?? [], limit, "image", isClosed, deliver);
        }
      })
      .catch((): void => {
        if (!isClosed()) {
          deliver([]);
        }
      });
  } catch {
    if (!isClosed()) {
      deliver([]);
    }
  }
}

export function pickFiles(
  context: common.UIAbilityContext,
  limit: number,
  filters: string[] | undefined,
  isClosed: () => boolean,
  deliver: (files: PickedDescriptor[]) => void,
): void {
  try {
    const documentPicker = new picker.DocumentViewPicker(context);
    const options = new picker.DocumentSelectOptions();
    options.maxSelectNumber = limit;
    if (filters && filters.length > 0) {
      options.fileSuffixFilters = filters;
    }
    documentPicker
      .select(options)
      .then((uris: Array<string>): void => {
        if (!isClosed()) {
          deliverPickedUris(uris ?? [], limit, "file", isClosed, deliver);
        }
      })
      .catch((): void => {
        if (!isClosed()) {
          deliver([]);
        }
      });
  } catch {
    if (!isClosed()) {
      deliver([]);
    }
  }
}

export async function openFileDialog(
  context: common.UIAbilityContext,
  count?: number,
  mode?: string,
  filters?: string[],
  defaultUri?: string,
): Promise<string[]> {
  const documentPicker = new picker.DocumentViewPicker(context);
  const options = new picker.DocumentSelectOptions();
  options.maxSelectNumber = Math.max(1, Math.min(500, count ?? 1));
  if (mode === "folders") {
    options.selectMode = picker.DocumentSelectMode.FOLDER;
  } else if (mode === "both") {
    options.selectMode = picker.DocumentSelectMode.MIXED;
  } else {
    options.selectMode = picker.DocumentSelectMode.FILE;
  }
  if (filters && filters.length > 0 && mode !== "folders") {
    options.fileSuffixFilters = filters;
  }
  if (defaultUri && defaultUri.length > 0) {
    options.defaultFilePathUri = defaultUri.includes("://")
      ? defaultUri
      : fileUri.getUriFromPath(defaultUri);
  }
  const uris = (await documentPicker.select(options)) ?? [];
  return uris.map((uri: string): string => {
    try {
      return uri.startsWith("file://") ? new fileUri.FileUri(uri).path : uri;
    } catch {
      return uri;
    }
  });
}

export async function saveFileDialog(
  context: common.UIAbilityContext,
  name?: string,
  filters?: string[],
  defaultUri?: string,
): Promise<string[]> {
  const documentPicker = new picker.DocumentViewPicker(context);
  const options = new picker.DocumentSaveOptions();
  if (name && name.length > 0) {
    options.newFileNames = [name];
  }
  if (filters && filters.length > 0) {
    options.fileSuffixChoices = filters;
  }
  if (defaultUri && defaultUri.length > 0) {
    options.defaultFilePathUri = defaultUri.includes("://")
      ? defaultUri
      : fileUri.getUriFromPath(defaultUri);
  }
  const uris = (await documentPicker.save(options)) ?? [];
  return uris.map((uri: string): string => {
    try {
      return uri.startsWith("file://") ? new fileUri.FileUri(uri).path : uri;
    } catch {
      return uri;
    }
  });
}

export class NativePicker implements PickerDriver {
  pickImages(
    limit: number,
    isClosed: () => boolean,
    deliver: (files: PickedDescriptor[]) => void,
  ): void {
    pickImages(limit, isClosed, deliver);
  }

  pickFiles(
    context: common.UIAbilityContext,
    limit: number,
    filters: string[] | undefined,
    isClosed: () => boolean,
    deliver: (files: PickedDescriptor[]) => void,
  ): void {
    pickFiles(context, limit, filters, isClosed, deliver);
  }

  async openFileDialog(
    context: common.UIAbilityContext,
    count?: number,
    mode?: string,
    filters?: string[],
    defaultUri?: string,
  ): Promise<string[]> {
    return openFileDialog(context, count, mode, filters, defaultUri);
  }

  async saveFileDialog(
    context: common.UIAbilityContext,
    name?: string,
    filters?: string[],
    defaultUri?: string,
  ): Promise<string[]> {
    return saveFileDialog(context, name, filters, defaultUri);
  }
}
