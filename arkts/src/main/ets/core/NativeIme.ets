import inputMethod from "@ohos.inputMethod";

export interface CustomImeWireCommand {
  op: string;
  nodeId?: number;
  windowId?: number;
  showKeyboard?: boolean;
  left?: number;
  top?: number;
  width?: number;
  height?: number;
  abandon?: boolean;
}

export type CustomImeEventCallback = (
  nodeId: number,
  kind: string,
  text: string,
  count: number,
) => void;

/**
 * Bridges HarmonyOS / OpenHarmony's public InputMethodFramework
 * (`@ohos.inputMethod`) to a focused non-native NSH `<View>` that listens
 * with `onTextInput`, enabling CJK/IME composition (`onCompositionChange`),
 * committed IME text (`onTextInput`), candidate window cursor tracking, and
 * soft-keyboard editing keys without competing with native `TextInput` /
 * `TextArea` editors.
 */
export class CustomImeController {
  private readonly controller: inputMethod.InputMethodController;
  private readonly emit: CustomImeEventCallback;
  private generation: number = 0;
  private activeNodeId: number = 0;
  private activeWindowId: number = 0;
  private attached: boolean = false;
  private attaching: boolean = false;
  private nativeEditorFocused: boolean = false;
  private alertInputActive: boolean = false;
  private previewBound: boolean = false;
  private listenersBound: boolean = false;
  private lastCursorKey: string = "";
  private lastCursor?: inputMethod.CursorInfo = undefined;
  private closed: boolean = false;

  private readonly onSetPreviewText = (text: string, _range: inputMethod.Range): void => {
    if (!this.closed && (this.attached || this.attaching) && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "preview", text, 0);
    }
  };

  private readonly onFinishTextPreview = (): void => {
    if (!this.closed && (this.attached || this.attaching) && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "finish-preview", "", 0);
    }
  };

  private readonly onInsertText = (text: string): void => {
    if (!this.closed && this.attached && this.activeNodeId > 0 && text.length > 0) {
      this.emit(this.activeNodeId, "insert", text, 0);
    }
  };

  private readonly onDeleteLeft = (length: number): void => {
    if (!this.closed && this.attached && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "delete-left", "", Math.max(1, Math.trunc(length)));
    }
  };

  private readonly onDeleteRight = (length: number): void => {
    if (!this.closed && this.attached && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "delete-right", "", Math.max(1, Math.trunc(length)));
    }
  };

  private readonly onSendFunctionKey = (key: inputMethod.FunctionKey): void => {
    if (!this.closed && this.attached && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "enter", "", key.enterKeyType);
    }
  };

  private readonly onMoveCursor = (direction: inputMethod.Direction): void => {
    if (!this.closed && this.attached && this.activeNodeId > 0) {
      this.emit(this.activeNodeId, "move-cursor", "", direction);
    }
  };

  private readonly onGetLeftText = (_length: number): string => "";
  private readonly onGetRightText = (_length: number): string => "";
  private readonly onGetTextIndex = (): number => 0;

  constructor(emit: CustomImeEventCallback, controller?: inputMethod.InputMethodController) {
    this.emit = emit;
    this.controller = controller ?? inputMethod.getController();
  }

  private isNativeTextOwnerActive(): boolean {
    return this.nativeEditorFocused || this.alertInputActive;
  }

  setNativeEditorFocused(focused: boolean): void {
    this.nativeEditorFocused = focused;
    if (focused) {
      // Yield IMF ownership immediately without calling controller.detach(),
      // so ArkUI's native TextInput / TextArea keeps its own IME session intact.
      this.detach(true);
    }
  }

  setAlertInputActive(active: boolean): void {
    this.alertInputActive = active;
    if (active) {
      // Yield IMF ownership before a native input alert opens so its TextInput
      // receives focus and keyboard presentation without racing detach().
      this.detach(true);
    }
  }

  execute(payload: string): void {
    if (this.closed) {
      return;
    }
    let command: CustomImeWireCommand;
    try {
      command = JSON.parse(payload) as CustomImeWireCommand;
    } catch {
      return;
    }
    if (command.op === "attach") {
      this.attach(command);
    } else if (command.op === "cursor") {
      this.updateCursor(command);
    } else if (command.op === "show") {
      this.showKeyboard(command);
    } else if (command.op === "detach") {
      this.detach(command.abandon === true);
    }
  }

  private buildCursor(command: CustomImeWireCommand): inputMethod.CursorInfo {
    return {
      left: Math.round(command.left ?? 0),
      top: Math.round(command.top ?? 0),
      width: Math.max(1, Math.round(command.width ?? 2)),
      height: Math.max(1, Math.round(command.height ?? 24)),
    };
  }

  private cursorKey(cursor: inputMethod.CursorInfo): string {
    return `${cursor.left},${cursor.top},${cursor.width},${cursor.height}`;
  }

  private bindPreviewListeners(): void {
    if (this.previewBound) {
      return;
    }
    try {
      this.controller.on("setPreviewText", this.onSetPreviewText);
      this.controller.on("finishTextPreview", this.onFinishTextPreview);
      this.previewBound = true;
    } catch {}
  }

  private unbindPreviewListeners(): void {
    if (!this.previewBound) {
      return;
    }
    this.previewBound = false;
    try {
      this.controller.off("setPreviewText", this.onSetPreviewText);
    } catch {}
    try {
      this.controller.off("finishTextPreview", this.onFinishTextPreview);
    } catch {}
  }

  private bindPostAttachListeners(): void {
    if (this.listenersBound) {
      return;
    }
    this.listenersBound = true;
    try {
      this.controller.on("insertText", this.onInsertText);
      this.controller.on("deleteLeft", this.onDeleteLeft);
      this.controller.on("deleteRight", this.onDeleteRight);
      this.controller.on("sendFunctionKey", this.onSendFunctionKey);
      this.controller.on("moveCursor", this.onMoveCursor);
      this.controller.on("getLeftTextOfCursor", this.onGetLeftText);
      this.controller.on("getRightTextOfCursor", this.onGetRightText);
      this.controller.on("getTextIndexAtCursor", this.onGetTextIndex);
    } catch {}
  }

  private unbindPostAttachListeners(): void {
    if (!this.listenersBound) {
      return;
    }
    this.listenersBound = false;
    try {
      this.controller.off("insertText", this.onInsertText);
    } catch {}
    try {
      this.controller.off("deleteLeft", this.onDeleteLeft);
    } catch {}
    try {
      this.controller.off("deleteRight", this.onDeleteRight);
    } catch {}
    try {
      this.controller.off("sendFunctionKey", this.onSendFunctionKey);
    } catch {}
    try {
      this.controller.off("moveCursor", this.onMoveCursor);
    } catch {}
    try {
      this.controller.off("getLeftTextOfCursor", this.onGetLeftText);
    } catch {}
    try {
      this.controller.off("getRightTextOfCursor", this.onGetRightText);
    } catch {}
    try {
      this.controller.off("getTextIndexAtCursor", this.onGetTextIndex);
    } catch {}
  }

  private attach(command: CustomImeWireCommand): void {
    if (this.closed || this.isNativeTextOwnerActive()) {
      return;
    }
    const nodeId = command.nodeId ?? 0;
    if (nodeId <= 0) {
      return;
    }
    const windowId = command.windowId ?? 0;
    const cursor = this.buildCursor(command);
    const key = this.cursorKey(cursor);

    if (
      (this.attached || this.attaching) &&
      this.activeNodeId === nodeId &&
      this.activeWindowId === windowId
    ) {
      this.lastCursor = cursor;
      if (key !== this.lastCursorKey) {
        this.lastCursorKey = key;
        if (this.attached) {
          try {
            this.controller.updateCursor(cursor).catch((): void => {});
          } catch {}
        }
      }
      return;
    }

    const gen = ++this.generation;
    this.unbindPostAttachListeners();
    this.attached = false;
    this.attaching = true;
    this.activeNodeId = nodeId;
    this.activeWindowId = windowId;
    this.lastCursor = cursor;
    this.lastCursorKey = key;

    // Preview callbacks must be subscribed before attach() on HarmonyOS.
    this.bindPreviewListeners();

    const config: inputMethod.TextConfig = {
      inputAttribute: {
        textInputType: inputMethod.TextInputType.TEXT,
        enterKeyType: inputMethod.EnterKeyType.UNSPECIFIED,
      },
      cursorInfo: cursor,
      selection: { start: 0, end: 0 },
      windowId: windowId > 0 ? windowId : undefined,
    };

    try {
      this.controller
        .attach(command.showKeyboard === true, config)
        .then((): void => {
          if (this.closed || this.generation !== gen || this.isNativeTextOwnerActive()) {
            // If we were blurred while attach() was in flight (and no native
            // editor or input alert took over), release the newly attached IMF session.
            if (!this.isNativeTextOwnerActive() && this.activeNodeId === 0) {
              try {
                this.controller.detach().catch((): void => {});
              } catch {}
            }
            return;
          }
          this.attaching = false;
          this.attached = true;
          this.bindPostAttachListeners();
          if (this.lastCursor !== undefined && this.lastCursorKey !== key) {
            try {
              this.controller.updateCursor(this.lastCursor).catch((): void => {});
            } catch {}
          }
        })
        .catch((): void => {
          if (this.generation === gen) {
            this.attaching = false;
            this.attached = false;
            this.activeNodeId = 0;
            this.activeWindowId = 0;
            this.lastCursorKey = "";
            this.lastCursor = undefined;
            this.unbindPreviewListeners();
          }
        });
    } catch {
      if (this.generation === gen) {
        this.attaching = false;
        this.attached = false;
        this.activeNodeId = 0;
        this.activeWindowId = 0;
        this.lastCursorKey = "";
        this.lastCursor = undefined;
        this.unbindPreviewListeners();
      }
    }
  }

  private updateCursor(command: CustomImeWireCommand): void {
    if (this.closed || (!this.attached && !this.attaching)) {
      return;
    }
    if ((command.nodeId ?? 0) !== this.activeNodeId) {
      return;
    }
    const cursor = this.buildCursor(command);
    const key = this.cursorKey(cursor);
    if (key === this.lastCursorKey) {
      return;
    }
    this.lastCursor = cursor;
    this.lastCursorKey = key;
    if (this.attached) {
      try {
        this.controller.updateCursor(cursor).catch((): void => {});
      } catch {}
    }
  }

  private showKeyboard(command: CustomImeWireCommand): void {
    if (this.closed || this.isNativeTextOwnerActive() || !this.attached) {
      return;
    }
    if ((command.nodeId ?? 0) !== this.activeNodeId) {
      return;
    }
    try {
      this.controller.showTextInput().catch((): void => {});
    } catch {}
  }

  detach(abandon: boolean): void {
    const wasActive = this.attached || this.attaching;
    this.generation += 1;
    this.attached = false;
    this.attaching = false;
    this.activeNodeId = 0;
    this.activeWindowId = 0;
    this.lastCursorKey = "";
    this.lastCursor = undefined;
    this.unbindPostAttachListeners();
    this.unbindPreviewListeners();
    if (!abandon && !this.isNativeTextOwnerActive() && wasActive) {
      try {
        this.controller.detach().catch((): void => {});
      } catch {}
    }
  }

  close(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.detach(false);
  }
}
