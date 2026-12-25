import { ColorMetrics } from "@kit.ArkUI";
import { UIContext } from "@ohos.arkui.UIContext";
import { ComponentContent, LengthMetrics } from "@ohos.arkui.node";
import {
  AdvancedDialogV2Button,
  AlertDialogV2,
  CustomContentDialogV2,
} from "@ohos.arkui.advanced.DialogV2";

interface NativeAlertButton {
  value?: string;
  title?: string;
  destructive?: boolean;
  style?: string;
  action: () => void;
}

export interface NativeAlertInput {
  text: string;
  placeholder?: string;
  selectAll: boolean;
  required: boolean;
  onChange: (value: string) => void;
}

export interface NativeAlertTheme {
  surface?: number;
  titleColor?: number;
  messageColor?: number;
  buttonColor?: number;
  destructiveColor?: number;
}

export interface NativeAlertOptions {
  ui: UIContext;
  title?: string;
  message: string;
  autoCancel: boolean;
  sheet: boolean;
  desktop?: boolean;
  dark?: boolean;
  appearance?: string;
  defaultButtonIndex?: number;
  focusButtonIndex?: number;
  theme?: NativeAlertTheme;
  input?: NativeAlertInput;
  buttons?: NativeAlertButton[];
  sheets?: NativeAlertButton[];
  confirm?: NativeAlertButton;
  onDidAppear?: () => void;
  onWillDisappear?: () => void;
  onDidDisappear: () => void;
}

function parseColorMode(appearance?: string): ThemeColorMode {
  if (appearance === "dark") {
    return ThemeColorMode.DARK;
  }
  if (appearance === "light") {
    return ThemeColorMode.LIGHT;
  }
  return ThemeColorMode.SYSTEM;
}

function argbHex(value: number): string {
  return "#" + (value >>> 0).toString(16).padStart(8, "0");
}

function isDestructive(item: NativeAlertButton): boolean {
  return item.style === "destructive" || item.destructive === true;
}

function resolveDefaultButtonIndex(
  rawButtons: NativeAlertButton[],
  explicit?: number,
): number {
  if (typeof explicit === "number" && Number.isInteger(explicit)) {
    return explicit >= 0 && explicit < rawButtons.length ? explicit : -1;
  }
  for (let i = rawButtons.length - 1; i >= 0; i--) {
    if (rawButtons[i].style === "default" || rawButtons[i].style === undefined) {
      if (!isDestructive(rawButtons[i])) {
        return i;
      }
    }
  }
  return -1;
}

function resolveFocusButtonIndex(
  rawButtons: NativeAlertButton[],
  defaultIndex: number,
  explicit?: number,
): number {
  if (typeof explicit === "number" && Number.isInteger(explicit)) {
    return explicit >= 0 && explicit < rawButtons.length ? explicit : -1;
  }
  if (defaultIndex >= 0) {
    return defaultIndex;
  }
  for (let i = rawButtons.length - 1; i >= 0; i--) {
    if (rawButtons[i].style === "cancel") {
      return i;
    }
  }
  return -1;
}

function resolveSheetBackground(options: NativeAlertOptions): ResourceColor {
  if (options.appearance === "dark" || (options.theme?.surface !== undefined && options.dark === true)) {
    return "#ff141418";
  }
  if (options.appearance === "light" || (options.theme?.surface !== undefined && options.dark === false)) {
    return "#fff1f3f5";
  }
  return $r("sys.color.background_secondary");
}

@ObservedV2
class AlertButtonState {
  readonly label: string;
  readonly destructive: boolean;
  readonly isCancel: boolean;
  readonly defaultFocus: boolean;
  @Trace enabled: boolean;
  readonly onClick: () => void;

  constructor(
    label: string,
    destructive: boolean,
    isCancel: boolean,
    defaultFocus: boolean,
    enabled: boolean,
    onClick: () => void,
  ) {
    this.label = label;
    this.destructive = destructive;
    this.isCancel = isCancel;
    this.defaultFocus = defaultFocus;
    this.enabled = enabled;
    this.onClick = onClick;
  }
}

class AlertContent {
  options: NativeAlertOptions;
  colorMode: ThemeColorMode;
  rawButtons: NativeAlertButton[];
  buttons: AdvancedDialogV2Button[];
  buttonStates: AlertButtonState[];
  actions: NativeAlertButton[];
  cancel?: NativeAlertButton;
  hasTitle: boolean;
  hasMessage: boolean;
  hasHeader: boolean;
  defaultButtonIndex: number;
  focusButtonIndex: number;
  inputValue: string;
  select: (button: NativeAlertButton) => void;
  updateInput: (value: string) => void;
  submitInput: (event?: SubmitEvent) => void;

  constructor(options: NativeAlertOptions, close: () => void) {
    this.options = options;
    this.colorMode = parseColorMode(options.appearance);
    this.rawButtons = options.buttons ?? [];
    this.inputValue = options.input?.text ?? "";
    this.hasTitle = (options.title ?? "").length > 0;
    this.hasMessage = (options.message ?? "").length > 0;
    this.hasHeader = this.hasTitle || this.hasMessage;
    this.defaultButtonIndex = resolveDefaultButtonIndex(
      this.rawButtons,
      options.defaultButtonIndex,
    );
    this.focusButtonIndex = resolveFocusButtonIndex(
      this.rawButtons,
      this.defaultButtonIndex,
      options.focusButtonIndex,
    );

    const canInvoke = (item: NativeAlertButton): boolean =>
      item.style === "cancel" ||
      this.options.input === undefined ||
      !this.options.input.required ||
      this.inputValue.length > 0;

    const requiredEmpty =
      options.input !== undefined && options.input.required && this.inputValue.length === 0;
    const theme = options.theme;

    const invokeButton = (item: NativeAlertButton): void => {
      if (!canInvoke(item)) {
        return;
      }
      item.action();
      close();
    };

    this.buttons = this.rawButtons.map((item: NativeAlertButton, index: number): AdvancedDialogV2Button => {
      const destructive = isDestructive(item);
      const customColor = destructive ? theme?.destructiveColor : theme?.buttonColor;
      return new AdvancedDialogV2Button({
        content: item.value ?? item.title ?? "",
        role: destructive ? ButtonRole.ERROR : ButtonRole.NORMAL,
        fontColor: customColor !== undefined ? ColorMetrics.numeric(customColor) : undefined,
        defaultFocus: options.input === undefined && index === this.focusButtonIndex,
        enabled: item.style === "cancel" || !requiredEmpty,
        action: (): void => invokeButton(item),
      });
    });

    this.buttonStates = this.rawButtons.map(
      (item: NativeAlertButton, index: number): AlertButtonState =>
        new AlertButtonState(
          item.value ?? item.title ?? "",
          isDestructive(item),
          item.style === "cancel",
          options.input === undefined && index === this.focusButtonIndex,
          item.style === "cancel" || !requiredEmpty,
          (): void => invokeButton(item),
        ),
    );

    this.actions = (options.sheets ?? []).slice();
    this.cancel = options.confirm;
    this.select = (item: NativeAlertButton): void => {
      item.action();
      close();
    };
    this.updateInput = (value: string): void => {
      this.inputValue = value;
      this.options.input?.onChange(value);
      if (this.options.input?.required) {
        const allow = value.length > 0;
        for (let i = 0; i < this.buttons.length; i++) {
          if (this.rawButtons[i]?.style !== "cancel") {
            this.buttons[i].enabled = allow;
            this.buttonStates[i].enabled = allow;
          }
        }
      }
    };
    this.submitInput = (event?: SubmitEvent): void => {
      if (
        (this.options.input?.required && this.inputValue.length === 0) ||
        this.defaultButtonIndex < 0 ||
        this.defaultButtonIndex >= this.rawButtons.length
      ) {
        event?.keepEditableState();
        return;
      }
      const target = this.rawButtons[this.defaultButtonIndex];
      if (!canInvoke(target)) {
        event?.keepEditableState();
        return;
      }
      target.action();
      close();
    };
  }
}

@ComponentV2
struct MultiButtonAlert {
  @Param title?: string = undefined;
  @Param message: string = "";
  @Param buttons: AdvancedDialogV2Button[] = [];
  @Param buttonStates: AlertButtonState[] = [];
  @Param theme?: NativeAlertTheme = undefined;
  @Param input?: NativeAlertInput = undefined;
  @Param ui?: UIContext = undefined;
  @Param onInputChange?: (value: string) => void = undefined;
  @Param onInputSubmit?: (event?: SubmitEvent) => void = undefined;
  private readonly inputController: TextInputController = new TextInputController();
  private initialSelectionApplied: boolean = false;
  private focusRetryTimer?: number = undefined;

  aboutToDisappear(): void {
    if (this.focusRetryTimer !== undefined) {
      clearTimeout(this.focusRetryTimer);
      this.focusRetryTimer = undefined;
    }
  }

  private hasTitle(): boolean {
    return this.title !== undefined && this.title.length > 0;
  }

  private customTitleInBody(): boolean {
    return this.hasTitle() && this.theme?.titleColor !== undefined;
  }

  private applyInitialInputSelection(): void {
    if (this.initialSelectionApplied || this.input === undefined) {
      return;
    }
    this.initialSelectionApplied = true;
    if (this.focusRetryTimer !== undefined) {
      clearTimeout(this.focusRetryTimer);
      this.focusRetryTimer = undefined;
    }
    const len = this.input.text.length;
    if (len === 0) {
      return;
    }
    const selectAll = this.input.selectAll;
    Promise.resolve().then((): void => {
      try {
        if (selectAll) {
          this.inputController.setTextSelection(0, len);
        } else {
          this.inputController.caretPosition(len);
        }
      } catch {}
    });
  }

  private requestInputFocus(): void {
    try {
      this.ui?.getFocusController().requestFocus("nsh-alert-input");
    } catch {}
    if (!this.initialSelectionApplied && this.focusRetryTimer === undefined) {
      this.focusRetryTimer = setTimeout((): void => {
        this.focusRetryTimer = undefined;
        if (!this.initialSelectionApplied) {
          try {
            this.ui?.getFocusController().requestFocus("nsh-alert-input");
          } catch {}
        }
      }, 60);
    }
  }

  private messageColor(): ResourceColor {
    if (this.hasTitle()) {
      return this.theme?.messageColor !== undefined
        ? argbHex(this.theme.messageColor)
        : $r("sys.color.font_secondary");
    }
    return this.theme?.titleColor !== undefined
      ? argbHex(this.theme.titleColor)
      : $r("sys.color.font_primary");
  }

  private buttonFontColor(state: AlertButtonState): ResourceColor {
    if (state.destructive) {
      return this.theme?.destructiveColor !== undefined
        ? argbHex(this.theme.destructiveColor)
        : $r("sys.color.warning");
    }
    return this.theme?.buttonColor !== undefined
      ? argbHex(this.theme.buttonColor)
      : $r("sys.color.font_emphasize");
  }

  @Builder
  private buildBody(includeTitle: boolean) {
    Column({ space: 12 }) {
      if (includeTitle && this.hasTitle()) {
        Text(this.title)
          .fontSize($r("sys.float.Title_S"))
          .fontWeight(FontWeight.Bold)
          .fontColor(
            this.theme?.titleColor !== undefined
              ? argbHex(this.theme.titleColor)
              : $r("sys.color.font_primary"),
          )
          .width("100%")
          .textAlign(TextAlign.Center);
      }
      if (this.message.length > 0) {
        Text(this.message)
          .fontSize(this.hasTitle() ? $r("sys.float.Body_M") : $r("sys.float.Body_L"))
          .fontColor(this.messageColor())
          .width("100%")
          .textAlign(TextAlign.Center);
      }
      if (this.input !== undefined) {
        TextInput({
          text: this.input.text,
          placeholder: this.input.placeholder ?? "",
          controller: this.inputController,
        })
          .id("nsh-alert-input")
          .width("100%")
          .fontColor(
            this.theme?.titleColor !== undefined
              ? argbHex(this.theme.titleColor)
              : $r("sys.color.font_primary"),
          )
          .placeholderColor(
            this.theme?.messageColor !== undefined
              ? argbHex(this.theme.messageColor)
              : $r("sys.color.font_secondary"),
          )
          .enterKeyType(EnterKeyType.Done)
          .defaultFocus(true)
          .onAppear((): void => {
            this.requestInputFocus();
          })
          .onFocus((): void => {
            this.applyInitialInputSelection();
          })
          .onChange((value: string): void => {
            this.onInputChange?.(value);
          })
          .onSubmit((_enterKey: EnterKeyType, event?: SubmitEvent): void => {
            this.onInputSubmit?.(event);
          });
      }
    }
    .width("100%");
  }

  build() {
    if (this.buttons.length <= 4) {
      CustomContentDialogV2({
        primaryTitle: this.hasTitle() && !this.customTitleInBody() ? this.title : undefined,
        contentAreaPadding: {
          top: LengthMetrics.vp(this.customTitleInBody() || !this.hasTitle() ? 24 : 0),
          bottom: LengthMetrics.vp(8),
          start: LengthMetrics.vp(24),
          end: LengthMetrics.vp(24),
        },
        contentBuilder: (): void => {
          this.buildBody(this.customTitleInBody());
        },
        buttons: this.buttons,
      });
    } else {
      // CustomContentDialogV2 caps buttons at 4; render a clean scrollable
      // dialog stack when an app supplies 5+ alert actions.
      Column({ space: 12 }) {
        Column() {
          this.buildBody(true);
        }
        .width("100%")
        .padding({ left: 24, right: 24, top: 24, bottom: 4 });

        Scroll() {
          Column({ space: 4 }) {
            ForEach(
              this.buttonStates,
              (state: AlertButtonState, index: number) => {
                if (index > 0) {
                  Divider().color($r("sys.color.comp_divider")).strokeWidth("1px");
                }
                Button(state.label, { type: ButtonType.Normal })
                  .width("100%")
                  .constraintSize({ minHeight: 44 })
                  .fontSize($r("sys.float.Body_L"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor(this.buttonFontColor(state))
                  .backgroundColor(Color.Transparent)
                  .enabled(state.enabled)
                  .opacity(state.enabled ? 1.0 : $r("sys.float.interactive_disable"))
                  .defaultFocus(state.defaultFocus)
                  .onClick((): void => state.onClick());
              },
              (state: AlertButtonState, index: number): string => `${index}:${state.label}`,
            );
          }
          .width("100%");
        }
        .constraintSize({ maxHeight: "48%" })
        .scrollBar(BarState.Auto)
        .width("100%")
        .padding({ left: 16, right: 16, bottom: 16 });
      }
      .width("100%");
    }
  }
}

@Builder
function nativeAlert(content: AlertContent) {
  WithTheme({ colorMode: content.colorMode }) {
    if (content.options.sheet) {
      Column() {
        if (content.hasHeader) {
          Column({ space: 4 }) {
            if (content.hasTitle) {
              Text(content.options.title)
                .fontSize($r("sys.float.Body_M"))
                .fontWeight(FontWeight.Medium)
                .fontColor(
                  content.options.theme?.titleColor !== undefined
                    ? argbHex(content.options.theme.titleColor)
                    : $r("sys.color.font_secondary"),
                )
                .textAlign(TextAlign.Center)
                .width("100%");
            }
            if (content.hasMessage) {
              Text(content.options.message)
                .fontSize($r("sys.float.Body_S"))
                .fontWeight(FontWeight.Regular)
                .fontColor(
                  content.options.theme?.messageColor !== undefined
                    ? argbHex(content.options.theme.messageColor)
                    : $r("sys.color.font_tertiary"),
                )
                .textAlign(TextAlign.Center)
                .width("100%");
            }
          }
          .width("100%")
          .padding({ left: 16, right: 16, top: 4, bottom: 12 });
        }
        if (content.actions.length > 0) {
          Scroll() {
            Column() {
              ForEach(content.actions, (item: NativeAlertButton, index: number) => {
                if (index > 0) {
                  Divider().color($r("sys.color.comp_divider")).strokeWidth("1px");
                }
                Button(item.title ?? item.value ?? "", { type: ButtonType.Normal })
                  .width("100%")
                  .constraintSize({ minHeight: 48 })
                  .fontSize($r("sys.float.Body_L"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor(
                    isDestructive(item)
                      ? content.options.theme?.destructiveColor !== undefined
                        ? argbHex(content.options.theme.destructiveColor)
                        : $r("sys.color.warning")
                      : content.options.theme?.titleColor !== undefined
                        ? argbHex(content.options.theme.titleColor)
                        : $r("sys.color.font_primary"),
                  )
                  .backgroundColor(Color.Transparent)
                  .onClick((): void => content.select(item));
              });
            }
            .width("100%");
          }
          .width("100%")
          .constraintSize({ maxHeight: "60%" })
          .scrollBar(BarState.Auto)
          .backgroundColor(
            content.options.theme?.surface !== undefined
              ? argbHex(content.options.theme.surface)
              : $r("sys.color.comp_background_list_card"),
          )
          .borderRadius($r("sys.float.corner_radius_level8"))
          .clip(true);
        }
        if (content.cancel) {
          Column() {
            Button(content.cancel.value ?? content.cancel.title ?? "", { type: ButtonType.Normal })
              .width("100%")
              .constraintSize({ minHeight: 48 })
              .fontSize($r("sys.float.Body_L"))
              .fontWeight(FontWeight.Medium)
              .fontColor(
                content.options.theme?.buttonColor !== undefined
                  ? argbHex(content.options.theme.buttonColor)
                  : $r("sys.color.font_emphasize"),
              )
              .backgroundColor(Color.Transparent)
              .onClick((): void => {
                if (content.cancel) {
                  content.select(content.cancel);
                }
              });
          }
          .width("100%")
          .margin({ top: content.actions.length > 0 ? $r("sys.float.padding_level4") : 0 })
          .backgroundColor(
            content.options.theme?.surface !== undefined
              ? argbHex(content.options.theme.surface)
              : $r("sys.color.comp_background_list_card"),
          )
          .borderRadius($r("sys.float.corner_radius_level8"))
          .clip(true);
        }
      }
      .id("nsh-native-sheet")
      .width("100%")
      .padding({
        left: $r("sys.float.padding_level8"),
        right: $r("sys.float.padding_level8"),
        top: $r("sys.float.padding_level6"),
        bottom: $r("sys.float.padding_level8"),
      });
    } else {
      Column() {
        if (
          content.options.input === undefined &&
          content.options.theme === undefined &&
          content.buttons.length <= 2 &&
          content.hasMessage
        ) {
          AlertDialogV2({
            primaryTitle: content.hasTitle ? content.options.title : undefined,
            content: content.options.message,
            primaryButton: content.buttons[0],
            secondaryButton: content.buttons[1],
          });
        } else {
          MultiButtonAlert({
            title: content.hasTitle ? content.options.title : undefined,
            message: content.options.message,
            buttons: content.buttons,
            buttonStates: content.buttonStates,
            theme: content.options.theme,
            input: content.options.input,
            ui: content.options.ui,
            onInputChange: content.updateInput,
            onInputSubmit: content.submitInput,
          });
        }
      }
      .width("82%")
      .constraintSize({ minWidth: 280, maxWidth: 360 })
      .borderRadius($r("sys.float.ohos_id_corner_radius_dialog"))
      .backgroundColor(
        content.options.theme?.surface !== undefined
          ? argbHex(content.options.theme.surface)
          : Color.Transparent,
      )
      .backgroundBlurStyle(
        content.options.theme?.surface !== undefined
          ? BlurStyle.NONE
          : BlurStyle.COMPONENT_ULTRA_THICK,
        { colorMode: content.colorMode },
      )
      .shadow(ShadowStyle.OUTER_DEFAULT_MD)
      .clip(true);
    }
  };
}

// Return a closer immediately. Close requests during native presentation take
// effect as soon as the same dialog is attached to this window.
export function showNativeAlert(options: NativeAlertOptions): () => void {
  const prompt = options.ui.getPromptAction();
  let mounted = false;
  let closing = false;
  let finished = false;
  let view: ComponentContent<AlertContent> | undefined;
  const finish = (): void => {
    if (finished) {
      return;
    }
    finished = true;
    view?.dispose();
    options.onDidDisappear();
  };
  const close = (): void => {
    closing = true;
    if (mounted && view && !finished) {
      mounted = false;
      try {
        const dismissal = options.sheet
          ? options.ui.closeBindSheet(view)
          : prompt.closeCustomDialog(view);
        dismissal.catch((error: Error) => {
          console.error("NSH dialog close", error.message);
          mounted = !finished;
        });
      } catch (error) {
        console.error("NSH dialog close", (error as Error).message);
        mounted = !finished;
      }
    }
  };
  view = new ComponentContent(
    options.ui,
    wrapBuilder(nativeAlert),
    new AlertContent(options, close),
  );
  const allowDismiss = (): boolean => closing || options.autoCancel;
  const sheetOptions: SheetOptions = {
    height: SheetSize.FIT_CONTENT,
    dragBar: false,
    backgroundColor: resolveSheetBackground(options),
    showClose: false,
    onWillDismiss: (event: DismissSheetAction): void => {
      if (allowDismiss()) {
        event.dismiss();
      }
    },
    onAppear: options.onDidAppear,
    onWillDisappear: options.onWillDisappear,
    onDisappear: finish,
  };
  try {
    const presentation = options.sheet
      ? options.ui.openBindSheet(view, sheetOptions)
      : prompt.openCustomDialog(view, {
          autoCancel: options.autoCancel,
          keyboardAvoidMode: KeyboardAvoidMode.DEFAULT,
          maskColor: options.desktop === true ? Color.Transparent : undefined,
          onWillDismiss: (event: DismissDialogAction): void => {
            if (allowDismiss()) {
              event.dismiss();
            }
          },
          onDidAppear: options.onDidAppear,
          onWillDisappear: options.onWillDisappear,
          onDidDisappear: finish,
        });
    presentation
      .then((): void => {
        mounted = !finished;
        if (closing) {
          close();
        }
      })
      .catch((error: Error) => {
        console.error("NSH dialog open", error.message);
        finish();
      });
  } catch (error) {
    console.error("NSH dialog open", (error as Error).message);
    finish();
  }
  return close;
}
