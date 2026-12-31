import { drawing } from "@kit.ArkGraphics2D";
import { BuilderNode, ComponentContent, FrameNode } from "@ohos.arkui.node";
import { UIContext } from "@ohos.arkui.UIContext";
import image from "@ohos.multimedia.image";
import {
  colorFilterForArgb,
  rasterizeSvgPixelMap,
  resolvePopupSurfaceColor,
  resolveSystemThemeColor,
  TabBarContext,
} from "./NativeTabBar";

const MAX_MENU_DEPTH: number = 8;

interface MobileMenuProperty {
  name: string;
  value: ESObject;
  removed: boolean;
}

interface MobileMenuItemWire {
  id?: string;
  label?: string;
  icon?: string;
  svg?: string;
  checked?: boolean;
  disabled?: boolean;
  destructive?: boolean;
  closeOnSelect?: boolean;
  items?: MobileMenuItemWire[];
  inline?: boolean;
  singleSelection?: boolean;
}

interface MobileMenuItem {
  id: string;
  label: string;
  svgKey?: string;
  svgPixelMap?: image.PixelMap;
  checked?: boolean;
  disabled: boolean;
  destructive: boolean;
  closeOnSelect: boolean;
  items: MobileMenuItem[];
  inline: boolean;
  singleSelection: boolean;
}

interface FlattenedMenuGroup {
  header?: string;
  singleSelection: boolean;
  items: MobileMenuItem[];
}

interface MobileMenuPoint {
  x?: number;
  y?: number;
}

interface MobileMenuContentParams {
  ui: UIContext;
  title?: string;
  items: MobileMenuItem[];
  singleSelection: boolean;
  colorMode: ThemeColorMode;
  onSelect: (id: string, closeOnSelect: boolean) => void;
}

interface MobileMenuLease {
  generation: number;
  content: ComponentContent<MobileMenuContentParams>;
  opening: Promise<void>;
  opened: boolean;
  closed: boolean;
  selected: boolean;
  disappeared: boolean;
  unmounted: boolean;
  disposed: boolean;
  appliedColor: string;
}

export interface MobileMenuHost {
  setColorMode(colorMode: ThemeColorMode): void;
  refresh(): void;
  dispose(): void;
}

function flattenMenuGroups(
  items: MobileMenuItem[],
  inheritedSingle: boolean = false,
): FlattenedMenuGroup[] {
  const groups: FlattenedMenuGroup[] = [];
  let current: MobileMenuItem[] = [];
  const flush = (): void => {
    if (current.length > 0) {
      groups.push({
        header: undefined,
        singleSelection: inheritedSingle,
        items: current,
      });
      current = [];
    }
  };
  for (const item of items) {
    if (item.inline && item.items.length > 0) {
      flush();
      const nested = flattenMenuGroups(item.items, item.singleSelection);
      let appliedHeader = item.label.length > 0 ? item.label : undefined;
      for (const group of nested) {
        if (group.items.length > 0) {
          groups.push({
            header: group.header ?? appliedHeader,
            singleSelection: group.singleSelection,
            items: group.items,
          });
          appliedHeader = undefined;
        }
      }
    } else {
      current.push(item);
    }
  }
  flush();
  return groups;
}

interface VisibleLevelEntry {
  item: MobileMenuItem;
  sectionKey: string;
}

function visibleLevelEntriesWithSection(
  items: MobileMenuItem[],
  sectionAncestry: string[] = [],
): VisibleLevelEntry[] {
  const out: VisibleLevelEntry[] = [];
  for (const item of items) {
    if (item.inline && item.items.length > 0) {
      const nextAncestry = sectionAncestry.slice();
      nextAncestry.push(JSON.stringify([item.id, item.label]));
      const nested = visibleLevelEntriesWithSection(item.items, nextAncestry);
      for (const child of nested) {
        out.push(child);
      }
    } else {
      out.push({ item, sectionKey: JSON.stringify(sectionAncestry) });
    }
  }
  return out;
}

function visibleLevelEntries(items: MobileMenuItem[]): MobileMenuItem[] {
  const out: MobileMenuItem[] = [];
  for (const item of items) {
    if (item.inline && item.items.length > 0) {
      const nested = visibleLevelEntries(item.items);
      for (const child of nested) {
        out.push(child);
      }
    } else {
      out.push(item);
    }
  }
  return out;
}

interface MobileSubMenuStep {
  id: string;
  label: string;
  index: number;
  sectionKey?: string;
}

interface ResolvedMenuLevel {
  title?: string;
  backLabel?: string;
  items: MobileMenuItem[];
  singleSelection: boolean;
  activePath: MobileSubMenuStep[];
}

interface MobileMenuRenderRow {
  kind: "back" | "title" | "divider" | "header" | "item";
  key: string;
  label: string;
  item?: MobileMenuItem;
  singleSelection: boolean;
  stepIndex: number;
  sectionKey: string;
}

function menuItemKey(item: MobileMenuItem, singleSelection: boolean, index: number): string {
  return JSON.stringify([
    index,
    item.id,
    item.label,
    singleSelection ? 1 : 0,
    item.checked === true ? 1 : item.checked === false ? 0 : -1,
    item.disabled ? 1 : 0,
    item.destructive ? 1 : 0,
    item.closeOnSelect ? 1 : 0,
    item.svgKey ?? "",
    item.svgPixelMap !== undefined ? 1 : 0,
    item.items.length,
  ]);
}

function resolveMenuLevel(
  rootTitle: string | undefined,
  rootItems: MobileMenuItem[],
  rootSingle: boolean,
  path: MobileSubMenuStep[],
): ResolvedMenuLevel {
  let title: string | undefined = rootTitle;
  let backLabel: string | undefined = undefined;
  let items: MobileMenuItem[] = rootItems;
  let singleSelection: boolean = rootSingle;
  const activePath: MobileSubMenuStep[] = [];
  for (let i = 0; i < path.length; i++) {
    const step = path[i];
    const entries = visibleLevelEntriesWithSection(items);
    let matched: VisibleLevelEntry | undefined = undefined;
    let matchedIdx = -1;
    if (step.id.length > 0) {
      // Named submenu IDs are authoritative: never re-bind a removed ID to another item by label.
      for (let j = 0; j < entries.length; j++) {
        const entry = entries[j];
        if (!entry.item.disabled && entry.item.items.length > 0 && entry.item.id === step.id) {
          matched = entry;
          matchedIdx = j;
          break;
        }
      }
    } else {
      const expectedSection = step.sectionKey ?? "[]";
      let matchCount = 0;
      let candidate: VisibleLevelEntry | undefined = undefined;
      let candidateIdx = -1;
      for (let j = 0; j < entries.length; j++) {
        const entry = entries[j];
        if (
          !entry.item.disabled &&
          entry.item.items.length > 0 &&
          entry.item.id.length === 0 &&
          entry.item.label === step.label &&
          entry.sectionKey === expectedSection
        ) {
          matchCount += 1;
          candidate = entry;
          candidateIdx = j;
        }
      }
      // Only re-bind an anonymous submenu when its (sectionKey, label) identity is unique;
      // truncate to the parent level if ambiguous instead of switching to another submenu.
      if (matchCount === 1 && candidate !== undefined) {
        matched = candidate;
        matchedIdx = candidateIdx;
      }
    }
    if (matched === undefined) {
      break;
    }
    activePath.push({
      id: matched.item.id,
      label: matched.item.label,
      index: matchedIdx,
      sectionKey: matched.sectionKey,
    });
    backLabel = matched.item.label;
    title = undefined;
    items = matched.item.items;
    singleSelection = matched.item.singleSelection;
  }
  return { title, backLabel, items, singleSelection, activePath };
}

function buildMobileMenuRows(level: ResolvedMenuLevel): MobileMenuRenderRow[] {
  const rows: MobileMenuRenderRow[] = [];
  const depth = level.activePath.length;
  if (depth > 0 && level.backLabel !== undefined) {
    rows.push({
      kind: "back",
      key: JSON.stringify(["back", depth, level.backLabel]),
      label: level.backLabel,
      singleSelection: false,
      stepIndex: -1,
      sectionKey: "[]",
    });
    rows.push({
      kind: "divider",
      key: `backdiv:${depth}`,
      label: "",
      singleSelection: false,
      stepIndex: -1,
      sectionKey: "[]",
    });
  } else if (level.title !== undefined && level.title.length > 0) {
    rows.push({
      kind: "title",
      key: JSON.stringify(["title", level.title]),
      label: level.title,
      singleSelection: false,
      stepIndex: -1,
      sectionKey: "[]",
    });
    rows.push({
      kind: "divider",
      key: "titlediv",
      label: "",
      singleSelection: false,
      stepIndex: -1,
      sectionKey: "[]",
    });
  }
  const visibleEntries = visibleLevelEntriesWithSection(level.items);
  const groups = flattenMenuGroups(level.items, level.singleSelection);
  let visibleIdx = 0;
  for (let g = 0; g < groups.length; g++) {
    const group = groups[g];
    if (g > 0) {
      rows.push({
        kind: "divider",
        key: `div:${depth}:${g}`,
        label: "",
        singleSelection: false,
        stepIndex: -1,
        sectionKey: "[]",
      });
    }
    if (group.header !== undefined && group.header.length > 0) {
      rows.push({
        kind: "header",
        key: JSON.stringify(["hdr", depth, g, group.header]),
        label: group.header,
        singleSelection: group.singleSelection,
        stepIndex: -1,
        sectionKey: "[]",
      });
    }
    for (let i = 0; i < group.items.length; i++) {
      const item = group.items[i];
      const sectionKey =
        visibleIdx < visibleEntries.length ? visibleEntries[visibleIdx].sectionKey : "[]";
      rows.push({
        kind: "item",
        key: JSON.stringify([
          "row",
          depth,
          g,
          visibleIdx,
          menuItemKey(item, group.singleSelection, i),
        ]),
        label: item.label,
        item,
        singleSelection: group.singleSelection,
        stepIndex: visibleIdx,
        sectionKey,
      });
      visibleIdx += 1;
    }
  }
  return rows;
}

function estimateLabelWidthVp(text: string): number {
  let width = 0;
  for (const ch of text) {
    const cp = ch.codePointAt(0) ?? 0;
    width += cp > 0x2e7f ? 17 : 9.5;
  }
  return width;
}

function estimateMobileMenuWidth(level: ResolvedMenuLevel): number {
  let maxVp = 188;
  if (level.title !== undefined && level.title.length > 0) {
    maxVp = Math.max(maxVp, Math.ceil(estimateLabelWidthVp(level.title) + 40));
  }
  if (level.backLabel !== undefined && level.backLabel.length > 0) {
    maxVp = Math.max(maxVp, Math.ceil(estimateLabelWidthVp(level.backLabel) + 68));
  }
  const groups = flattenMenuGroups(level.items, level.singleSelection);
  for (let g = 0; g < groups.length; g++) {
    const group = groups[g];
    if (group.header !== undefined && group.header.length > 0) {
      maxVp = Math.max(maxVp, Math.ceil(estimateLabelWidthVp(group.header) + 40));
    }
    for (let i = 0; i < group.items.length; i++) {
      const item = group.items[i];
      const leading = item.svgPixelMap !== undefined ? 32 : 0;
      const trailing =
        item.items.length > 0 || group.singleSelection || item.checked !== undefined ? 32 : 0;
      const needed = Math.ceil(40 + leading + estimateLabelWidthVp(item.label) + trailing);
      if (needed > maxVp) {
        maxVp = needed;
      }
    }
  }
  return Math.max(188, Math.min(320, maxVp));
}

function resolveMenuIconFilter(
  ui: UIContext,
  colorMode: ThemeColorMode,
  destructive: boolean,
): drawing.ColorFilter {
  if (destructive) {
    return colorFilterForArgb(
      resolveSystemThemeColor(ui, colorMode, $r("sys.color.warning"), 0xffe84026, 0xffd94838),
    );
  }
  return colorFilterForArgb(
    resolveSystemThemeColor(ui, colorMode, $r("sys.color.icon_primary"), 0xe5000000, 0xdbffffff),
  );
}

@ComponentV2
struct MobileMenuSubView {
  @Require @Param ui: UIContext;
  @Param title?: string = undefined;
  @Require @Param items: MobileMenuItem[];
  @Param singleSelection: boolean = false;
  @Require @Param colorMode: ThemeColorMode;
  @Require @Param onSelect: (id: string, closeOnSelect: boolean) => void;
  @Local subPath: MobileSubMenuStep[] = [];
  @Local pressedKey: string = "";

  @Computed
  get resolvedLevel(): ResolvedMenuLevel {
    return resolveMenuLevel(this.title, this.items, this.singleSelection, this.subPath);
  }

  @Computed
  get menuRows(): MobileMenuRenderRow[] {
    return buildMobileMenuRows(this.resolvedLevel);
  }

  @Computed
  get menuWidth(): number {
    return estimateMobileMenuWidth(this.resolvedLevel);
  }

  @Monitor("items")
  onItemsChanged(): void {
    if (this.subPath.length === 0) {
      return;
    }
    const normalized = resolveMenuLevel(
      this.title,
      this.items,
      this.singleSelection,
      this.subPath,
    ).activePath;
    let changed = normalized.length !== this.subPath.length;
    if (!changed) {
      for (let i = 0; i < normalized.length; i++) {
        if (
          normalized[i].id !== this.subPath[i].id ||
          normalized[i].label !== this.subPath[i].label ||
          normalized[i].index !== this.subPath[i].index ||
          normalized[i].sectionKey !== this.subPath[i].sectionKey
        ) {
          changed = true;
          break;
        }
      }
    }
    if (changed) {
      this.subPath = normalized;
    }
  }

  build() {
    Scroll() {
      Column() {
        ForEach(
          this.menuRows,
          (row: MobileMenuRenderRow) => {
            if (row.kind === "back") {
              Row({ space: 6 }) {
                SymbolGlyph($r("sys.symbol.chevron_left"))
                  .fontSize("20vp")
                  .fontColor([$r("sys.color.icon_secondary")]);
                Text(row.label)
                  .fontSize($r("sys.float.Subtitle_S"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor($r("sys.color.font_secondary"))
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                  .layoutWeight(1);
              }
              .width("100%")
              .constraintSize({ minHeight: 44 })
              .padding({
                left: $r("sys.float.padding_level6"),
                right: $r("sys.float.padding_level6"),
                top: $r("sys.float.padding_level3"),
                bottom: $r("sys.float.padding_level3"),
              })
              .borderRadius($r("sys.float.corner_radius_level4"))
              .backgroundColor(
                this.pressedKey === row.key
                  ? $r("sys.color.interactive_click")
                  : Color.Transparent,
              )
              .alignItems(VerticalAlign.Center)
              .onTouch((event: TouchEvent): void => {
                if (event.type === TouchType.Down) {
                  this.pressedKey = row.key;
                } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
                  if (this.pressedKey === row.key) {
                    this.pressedKey = "";
                  }
                }
              })
              .onClick((): void => {
                if (this.pressedKey === row.key) {
                  this.pressedKey = "";
                }
                const activePath = this.resolvedLevel.activePath;
                this.subPath = activePath.slice(0, Math.max(0, activePath.length - 1));
              });
            } else if (row.kind === "title") {
              Row() {
                Text(row.label)
                  .fontSize($r("sys.float.Subtitle_S"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor($r("sys.color.font_secondary"))
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis });
              }
              .width("100%")
              .constraintSize({ minHeight: 36 })
              .padding({
                left: $r("sys.float.padding_level6"),
                right: $r("sys.float.padding_level6"),
                top: $r("sys.float.padding_level3"),
                bottom: $r("sys.float.padding_level3"),
              })
              .alignItems(VerticalAlign.Center);
            } else if (row.kind === "divider") {
              Divider()
                .color($r("sys.color.comp_divider"))
                .strokeWidth("1px")
                .margin({
                  left: $r("sys.float.padding_level6"),
                  right: $r("sys.float.padding_level6"),
                  top: 2,
                  bottom: 2,
                });
            } else if (row.kind === "header") {
              Row() {
                Text(row.label)
                  .fontSize($r("sys.float.Caption_L"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor($r("sys.color.font_secondary"))
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis });
              }
              .width("100%")
              .constraintSize({ minHeight: 32 })
              .padding({
                left: $r("sys.float.padding_level6"),
                right: $r("sys.float.padding_level6"),
                top: $r("sys.float.padding_level3"),
                bottom: $r("sys.float.padding_level3"),
              })
              .alignItems(VerticalAlign.Center);
            } else if (row.item !== undefined) {
              Row({ space: 8 }) {
                if (row.item.svgPixelMap !== undefined) {
                  Image(row.item.svgPixelMap)
                    .width(24)
                    .height(24)
                    .objectFit(ImageFit.Contain)
                    .colorFilter(resolveMenuIconFilter(this.ui, this.colorMode, row.item.destructive));
                }
                Text(row.item.label)
                  .fontSize($r("sys.float.Body_L"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor(
                    row.item.destructive ? $r("sys.color.warning") : $r("sys.color.font_primary"),
                  )
                  .maxLines(1)
                  .textOverflow({ overflow: TextOverflow.Ellipsis })
                  .layoutWeight(1);
                if (row.item.items.length > 0) {
                  SymbolGlyph($r("sys.symbol.chevron_right"))
                    .fontSize("20vp")
                    .fontColor([$r("sys.color.icon_tertiary")]);
                } else if (row.singleSelection) {
                  SymbolGlyph(
                    row.item.checked === true
                      ? $r("sys.symbol.checkmark_circle_fill")
                      : $r("sys.symbol.circle"),
                  )
                    .fontSize("24vp")
                    .fontColor([
                      row.item.checked === true
                        ? $r("sys.color.comp_background_emphasize")
                        : $r("sys.color.icon_fourth"),
                    ]);
                } else if (row.item.checked !== undefined) {
                  Row() {
                    if (row.item.checked === true) {
                      SymbolGlyph($r("sys.symbol.checkmark"))
                        .fontSize("24vp")
                        .fontColor([$r("sys.color.icon_primary")]);
                    }
                  }
                  .width(24)
                  .height(24)
                  .justifyContent(FlexAlign.Center)
                  .alignItems(VerticalAlign.Center);
                }
              }
              .width("100%")
              .constraintSize({ minHeight: 48 })
              .padding({
                left: $r("sys.float.padding_level6"),
                right: $r("sys.float.padding_level6"),
                top: $r("sys.float.padding_level4"),
                bottom: $r("sys.float.padding_level4"),
              })
              .borderRadius($r("sys.float.corner_radius_level4"))
              .backgroundColor(
                !row.item.disabled && this.pressedKey === row.key
                  ? $r("sys.color.interactive_click")
                  : Color.Transparent,
              )
              .alignItems(VerticalAlign.Center)
              .enabled(!row.item.disabled)
              .opacity(row.item.disabled ? $r("sys.float.interactive_disable") : 1.0)
              .accessibilityRole(
                row.item.items.length > 0
                  ? AccessibilityRoleType.MENU_ITEM
                  : row.singleSelection
                    ? AccessibilityRoleType.RADIO
                    : row.item.checked !== undefined
                      ? AccessibilityRoleType.CHECKBOX
                      : AccessibilityRoleType.MENU_ITEM,
              )
              .accessibilityChecked(
                row.item.items.length === 0 && row.item.checked !== undefined
                  ? row.item.checked
                  : undefined,
              )
              .onTouch((event: TouchEvent): void => {
                if (row.item === undefined || row.item.disabled) {
                  return;
                }
                if (event.type === TouchType.Down) {
                  this.pressedKey = row.key;
                } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
                  if (this.pressedKey === row.key) {
                    this.pressedKey = "";
                  }
                }
              })
              .onClick((): void => {
                const target = row.item;
                if (target === undefined || target.disabled) {
                  return;
                }
                if (this.pressedKey === row.key) {
                  this.pressedKey = "";
                }
                if (target.items.length > 0) {
                  const nextPath = this.resolvedLevel.activePath.slice();
                  nextPath.push({
                    id: target.id,
                    label: target.label,
                    index: row.stepIndex,
                    sectionKey: row.sectionKey,
                  });
                  this.subPath = nextPath;
                } else {
                  this.onSelect(target.id, target.closeOnSelect);
                }
              });
            }
          },
          (row: MobileMenuRenderRow): string => row.key,
        );
      }
      .width(this.menuWidth)
      .padding(4);
    }
    .width(this.menuWidth)
    .constraintSize({ maxHeight: 420 })
    .scrollBar(BarState.Auto);
  }
}

@Builder
function mobileMenuBuilder(params: MobileMenuContentParams) {
  WithTheme({ colorMode: params.colorMode }) {
    MobileMenuSubView({
      ui: params.ui,
      title: params.title,
      items: params.items,
      singleSelection: params.singleSelection,
      colorMode: params.colorMode,
      onSelect: params.onSelect,
    });
  };
}

@ObservedV2
class MenuButtonState {
  @Trace widthVp: number = 0;
  @Trace heightVp: number = 0;
  @Trace disabled: boolean = false;
  @Trace accessibilityLabel: string = "";
  @Trace accessibilityHint: string = "";
  readonly onActivate: () => void;
  constructor(onActivate: () => void) {
    this.onActivate = onActivate;
  }
}

@ComponentV2
struct NativeMenuButtonView {
  @Require @Param state: MenuButtonState;

  build() {
    Stack()
      .width(this.state.widthVp > 0 ? this.state.widthVp : "100%")
      .height(this.state.heightVp > 0 ? this.state.heightVp : "100%")
      .backgroundColor(Color.Transparent)
      .hitTestBehavior(HitTestMode.Block)
      .enabled(!this.state.disabled)
      .accessibilityText(this.state.accessibilityLabel)
      .accessibilityDescription(this.state.accessibilityHint)
      .onClick((): void => {
        if (!this.state.disabled) {
          this.state.onActivate();
        }
      });
  }
}

@Builder
function menuButtonBuilder(state: MenuButtonState) {
  NativeMenuButtonView({ state });
}

@ObservedV2
class ContextMenuAnchorState {
  @Trace widthVp: number = 0;
  @Trace heightVp: number = 0;
}

@ComponentV2
struct NativeContextMenuAnchorView {
  @Require @Param state: ContextMenuAnchorState;

  build() {
    Stack()
      .width(this.state.widthVp > 0 ? this.state.widthVp : "100%")
      .height(this.state.heightVp > 0 ? this.state.heightVp : "100%")
      .backgroundColor(Color.Transparent)
      .hitTestBehavior(HitTestMode.None);
  }
}

@Builder
function contextMenuAnchorBuilder(state: ContextMenuAnchorState) {
  NativeContextMenuAnchorView({ state });
}

abstract class BaseMobileMenu implements MobileMenuHost {
  protected readonly ui: UIContext;
  protected readonly context: TabBarContext;
  protected readonly mounted?: Set<MobileMenuHost>;
  protected readonly svgCache: Map<string, image.PixelMap | null> = new Map();
  protected items: MobileMenuItem[] = [];
  protected title?: string = undefined;
  protected disabled: boolean = false;
  protected colorMode: ThemeColorMode;
  protected closed: boolean = false;
  protected lease?: MobileMenuLease = undefined;
  protected generation: number = 0;
  private readonly closingLeases: Set<MobileMenuLease> = new Set<MobileMenuLease>();

  constructor(
    ui: UIContext,
    context: TabBarContext,
    mounted?: Set<MobileMenuHost>,
    colorMode: ThemeColorMode = ThemeColorMode.SYSTEM,
  ) {
    this.ui = ui;
    this.context = context;
    this.mounted = mounted;
    this.colorMode = colorMode;
    this.mounted?.add(this);
  }

  protected abstract anchorFrameNode(): FrameNode | null;
  protected abstract onMenuOpened(): void;
  protected abstract onMenuSelected(id: string, closeOnSelect: boolean): void;
  protected abstract onMenuDismissed(selected: boolean): void;

  private iconPixelSize(): number {
    try {
      const px = Math.round(this.ui.vp2px(24));
      if (Number.isFinite(px) && px >= 24) {
        return Math.min(192, px);
      }
    } catch {}
    return 72;
  }

  protected resolveMenuItems(
    raw: MobileMenuItemWire[],
    evicted: image.PixelMap[],
    keep: Set<string> = new Set(),
    depth: number = 0,
  ): MobileMenuItem[] {
    const resolved: MobileMenuItem[] = [];
    const maxPx = this.iconPixelSize();
    for (const wire of raw) {
      if (wire == null || typeof wire !== "object") {
        continue;
      }
      const svg = typeof wire.svg === "string" && wire.svg.length > 0 ? wire.svg : undefined;
      if (svg !== undefined) {
        keep.add(svg);
      }
      const children =
        depth + 1 < MAX_MENU_DEPTH && Array.isArray(wire.items)
          ? this.resolveMenuItems(wire.items, evicted, keep, depth + 1)
          : [];
      resolved.push({
        id: typeof wire.id === "string" ? wire.id : "",
        label: typeof wire.label === "string" ? wire.label : "",
        svgKey: svg,
        svgPixelMap:
          svg !== undefined
            ? rasterizeSvgPixelMap(this.context, svg, maxPx, this.svgCache)
            : undefined,
        checked: typeof wire.checked === "boolean" ? wire.checked : undefined,
        disabled: wire.disabled === true,
        destructive: wire.destructive === true,
        closeOnSelect: wire.closeOnSelect !== false,
        items: children,
        inline: wire.inline === true,
        singleSelection: wire.singleSelection === true,
      });
    }
    if (depth === 0) {
      this.svgCache.forEach((pixelMap: image.PixelMap | null, key: string): void => {
        if (!keep.has(key)) {
          this.svgCache.delete(key);
          if (pixelMap !== null) {
            evicted.push(pixelMap);
          }
        }
      });
    }
    return resolved;
  }

  protected releaseEvicted(evicted: image.PixelMap[]): void {
    if (evicted.length > 0) {
      setTimeout((): void => {
        for (const pixelMap of evicted) {
          pixelMap.release().catch((): void => {});
        }
      }, 0);
    }
  }

  protected openPopup(offset?: MobileMenuPoint): boolean {
    if (this.closed || this.disabled || this.items.length === 0) {
      return false;
    }
    const anchor = this.anchorFrameNode();
    if (anchor === null) {
      return false;
    }
    const uniqueId = anchor.getUniqueId();
    if (!Number.isFinite(uniqueId) || uniqueId <= 0) {
      return false;
    }
    this.closePopup();
    this.generation += 1;
    const gen = this.generation;
    const content = new ComponentContent<MobileMenuContentParams>(
      this.ui,
      wrapBuilder(mobileMenuBuilder),
      this.buildContentParams(gen),
      { nestingBuilderSupported: true },
    );
    const popupColor = this.popupBackgroundColor();
    const lease: MobileMenuLease = {
      generation: gen,
      content,
      opening: Promise.resolve(),
      opened: false,
      closed: false,
      selected: false,
      disappeared: false,
      unmounted: false,
      disposed: false,
      appliedColor: popupColor,
    };
    this.lease = lease;
    const options: PopupCommonOptions = {
      placement: Placement.BottomLeft,
      offset:
        offset !== undefined && offset.x !== undefined && offset.y !== undefined
          ? { x: offset.x, y: offset.y }
          : undefined,
      targetSpace: 4,
      enableArrow: false,
      mask: true,
      autoCancel: true,
      focusable: true,
      showInSubWindow: false,
      radius: 16,
      popupColor: popupColor,
      backgroundBlurStyle: BlurStyle.COMPONENT_ULTRA_THICK,
      onStateChange: (event: PopupStateChangeParam): void => {
        if (!event.isVisible) {
          lease.unmounted = true;
          this.closingLeases.delete(lease);
          const wasDisappeared = lease.disappeared;
          lease.disappeared = true;
          const selected = lease.selected;
          if (this.lease === lease) {
            this.lease = undefined;
          }
          this.disposeLeaseContent(lease);
          if (!wasDisappeared && !this.closed && lease.generation === this.generation) {
            this.onMenuDismissed(selected);
          }
        }
      },
    };
    try {
      lease.opening = this.ui.getPromptAction().openPopup(content, { id: uniqueId }, options);
      lease.opening
        .then((): void => {
          if (
            !this.closed &&
            !lease.closed &&
            !lease.disappeared &&
            this.lease === lease &&
            lease.generation === this.generation
          ) {
            lease.opened = true;
            this.onMenuOpened();
          }
        })
        .catch((error: Error): void => {
          lease.unmounted = true;
          this.closingLeases.delete(lease);
          const wasDisappeared = lease.disappeared;
          lease.disappeared = true;
          console.warn(`[NSH] mobile menu open failed: ${String(error)}`);
          if (this.lease === lease) {
            this.lease = undefined;
          }
          this.disposeLeaseContent(lease);
          if (!wasDisappeared && !this.closed && lease.generation === this.generation) {
            this.onMenuDismissed(false);
          }
        });
      return true;
    } catch (error) {
      lease.unmounted = true;
      this.closingLeases.delete(lease);
      lease.disappeared = true;
      console.warn(`[NSH] mobile menu open threw: ${String(error)}`);
      if (this.lease === lease) {
        this.lease = undefined;
      }
      this.disposeLeaseContent(lease);
      return false;
    }
  }

  private buildContentParams(gen: number): MobileMenuContentParams {
    return {
      ui: this.ui,
      title: this.title,
      items: this.items,
      singleSelection: false,
      colorMode: this.colorMode,
      onSelect: (id: string, closeOnSelect: boolean): void => {
        const active = this.lease;
        if (this.closed || active === undefined || active.generation !== gen) {
          return;
        }
        if (closeOnSelect) {
          active.selected = true;
          this.onMenuSelected(id, true);
          this.closeLease(active);
        } else {
          this.onMenuSelected(id, false);
        }
      },
    };
  }

  private popupBackgroundColor(): string {
    return resolvePopupSurfaceColor(this.ui, this.colorMode);
  }

  protected refreshOpenPopup(): void {
    const active = this.lease;
    if (this.closed || active === undefined || active.closed || active.disappeared) {
      return;
    }
    if (this.disabled || this.items.length === 0) {
      this.closePopup();
      return;
    }
    try {
      active.content.update(this.buildContentParams(active.generation));
      const popupColor = this.popupBackgroundColor();
      if (popupColor !== active.appliedColor) {
        active.opening
          .then((): Promise<void> => {
            if (this.closed || this.lease !== active || active.closed || active.disappeared) {
              return Promise.resolve();
            }
            return this.ui
              .getPromptAction()
              .updatePopup(active.content, { popupColor }, true)
              .then((): void => {
                if (this.lease === active && !active.closed && !active.disappeared) {
                  active.appliedColor = popupColor;
                }
              });
          })
          .catch((): void => {});
      }
    } catch {}
  }

  protected closePopup(): void {
    const active = this.lease;
    if (active !== undefined) {
      this.lease = undefined;
      this.closeLease(active);
    }
  }

  private closeLease(lease: MobileMenuLease): void {
    if (lease.closed) {
      return;
    }
    lease.closed = true;
    if (this.lease === lease) {
      this.lease = undefined;
    }
    if (!lease.unmounted) {
      this.closingLeases.add(lease);
    }
    lease.opening
      .then((): Promise<void> =>
        lease.disappeared || lease.unmounted
          ? Promise.resolve()
          : this.ui.getPromptAction().closePopup(lease.content),
      )
      .catch((): void => {})
      .finally((): void => {
        const wasDisappeared = lease.disappeared;
        lease.disappeared = true;
        if (!wasDisappeared && !this.closed && lease.generation === this.generation) {
          this.onMenuDismissed(lease.selected);
        }
        if (lease.unmounted) {
          this.closingLeases.delete(lease);
          this.disposeLeaseContent(lease);
        } else {
          setTimeout((): void => {
            if (!lease.unmounted) {
              lease.unmounted = true;
              this.closingLeases.delete(lease);
              this.disposeLeaseContent(lease);
            }
          }, 350);
        }
      });
  }

  private disposeLeaseContent(lease: MobileMenuLease): void {
    if (!lease.closed) {
      lease.closed = true;
    }
    if (lease.disposed) {
      return;
    }
    lease.disposed = true;
    try {
      lease.content.dispose();
    } catch {}
  }

  testIsOpen(): boolean {
    return (
      !this.closed &&
      this.lease !== undefined &&
      this.lease.opened &&
      !this.lease.closed &&
      !this.lease.disappeared
    );
  }

  testIsAnimating(): boolean {
    return !this.closed && (
      this.closingLeases.size > 0 ||
      (this.lease !== undefined && !this.lease.opened && !this.lease.closed && !this.lease.disappeared)
    );
  }

  testChooseItem(path: string[]): string | null {
    const active = this.lease;
    if (
      this.closed ||
      active === undefined ||
      !active.opened ||
      active.closed ||
      active.disappeared
    ) {
      return "no context menu is open";
    }
    if (path.length === 0) {
      return "menu item path is empty";
    }
    let level: MobileMenuItem[] = this.items;
    for (let i = 0; i < path.length; i++) {
      const target = path[i];
      const entries = visibleLevelEntries(level);
      const found = entries.find(
        (entry: MobileMenuItem): boolean => !entry.disabled && entry.label === target,
      );
      if (found === undefined) {
        const labels = entries
          .filter((entry: MobileMenuItem): boolean => !entry.disabled)
          .map((entry: MobileMenuItem): string => entry.label);
        return `the menu has no item ${JSON.stringify(target)}; it shows: ${labels.join(", ")}`;
      }
      if (i + 1 < path.length) {
        if (found.items.length === 0) {
          return `menu item ${JSON.stringify(target)} is not a submenu`;
        }
        level = found.items;
      } else {
        if (found.items.length > 0) {
          return `menu item ${JSON.stringify(target)} is a submenu`;
        }
        if (found.closeOnSelect) {
          active.selected = true;
          this.onMenuSelected(found.id, true);
          this.closeLease(active);
        } else {
          this.onMenuSelected(found.id, false);
        }
        return null;
      }
    }
    return "no context menu is open";
  }

  testClose(): boolean {
    const active = this.lease;
    if (!this.testIsOpen() || active === undefined) {
      return false;
    }
    this.closeLease(active);
    return true;
  }

  setColorMode(colorMode: ThemeColorMode): void {
    if (this.closed || this.colorMode === colorMode) {
      return;
    }
    this.colorMode = colorMode;
    this.refreshOpenPopup();
  }

  refresh(): void {}

  protected disposeBase(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.mounted?.delete(this);
    this.closePopup();
    this.closingLeases.clear();
    this.svgCache.forEach((pixelMap: image.PixelMap | null): void => {
      if (pixelMap !== null) {
        pixelMap.release().catch((): void => {});
      }
    });
    this.svgCache.clear();
  }

  abstract dispose(): void;
}

export class NativeMenuButton extends BaseMobileMenu {
  readonly node: FrameNode;
  private readonly builder: BuilderNode<[MenuButtonState]>;
  private readonly state: MenuButtonState;

  constructor(
    ui: UIContext,
    context: TabBarContext,
    mounted?: Set<MobileMenuHost>,
    colorMode: ThemeColorMode = ThemeColorMode.SYSTEM,
  ) {
    super(ui, context, mounted, colorMode);
    this.state = new MenuButtonState((): void => {
      this.openPopup();
    });
    this.builder = new BuilderNode<[MenuButtonState]>(ui);
    this.builder.build(wrapBuilder(menuButtonBuilder), this.state);
    this.node = this.builder.getFrameNode()!;
  }

  setSize(width: number, height: number): void {
    if (!this.closed && Number.isFinite(width) && Number.isFinite(height)) {
      this.state.widthVp = Math.max(0, width);
      this.state.heightVp = Math.max(0, height);
    }
  }

  protected anchorFrameNode(): FrameNode | null {
    return this.node;
  }

  protected onMenuOpened(): void {}

  protected onMenuSelected(id: string, closeOnSelect: boolean): void {
    this.context.emit?.(closeOnSelect ? "select" : "selectOpen", id);
  }

  protected onMenuDismissed(_selected: boolean): void {}

  updateProps(changes: MobileMenuProperty[]): void {
    if (this.closed) {
      return;
    }
    const evicted: image.PixelMap[] = [];
    for (const change of changes) {
      const propName = change.name.startsWith("$") ? change.name.slice(1) : change.name;
      switch (propName) {
        case "items":
          this.items =
            change.removed || !Array.isArray(change.value)
              ? this.resolveMenuItems([], evicted)
              : this.resolveMenuItems(change.value as MobileMenuItemWire[], evicted);
          break;
        case "title":
          this.title =
            change.removed || typeof change.value !== "string" || change.value.length === 0
              ? undefined
              : change.value;
          break;
        case "disabled":
          this.disabled = !change.removed && change.value === true;
          this.state.disabled = this.disabled;
          if (this.disabled) {
            this.closePopup();
          }
          break;
        case "accessibilityLabel":
          this.state.accessibilityLabel =
            change.removed || typeof change.value !== "string" ? "" : change.value;
          break;
        case "accessibilityHint":
          this.state.accessibilityHint =
            change.removed || typeof change.value !== "string" ? "" : change.value;
          break;
      }
    }
    this.releaseEvicted(evicted);
    this.refreshOpenPopup();
  }

  dispose(): void {
    if (!this.closed) {
      this.disposeBase();
      this.builder.dispose();
    }
  }
}

export class NativeContextMenu extends BaseMobileMenu {
  readonly node: FrameNode;
  private readonly builder: BuilderNode<[ContextMenuAnchorState]>;
  private readonly anchorState: ContextMenuAnchorState = new ContextMenuAnchorState();
  private isOpenRequested: boolean = false;
  private touchAt?: MobileMenuPoint = undefined;

  constructor(
    ui: UIContext,
    context: TabBarContext,
    mounted?: Set<MobileMenuHost>,
    colorMode: ThemeColorMode = ThemeColorMode.SYSTEM,
  ) {
    super(ui, context, mounted, colorMode);
    this.builder = new BuilderNode<[ContextMenuAnchorState]>(ui);
    this.builder.build(wrapBuilder(contextMenuAnchorBuilder), this.anchorState);
    this.node = this.builder.getFrameNode()!;
  }

  setSize(width: number, height: number): void {
    if (!this.closed && Number.isFinite(width) && Number.isFinite(height)) {
      this.anchorState.widthVp = Math.max(0, width);
      this.anchorState.heightVp = Math.max(0, height);
    }
  }

  protected anchorFrameNode(): FrameNode | null {
    return this.node;
  }

  protected onMenuOpened(): void {
    this.context.emit?.("open", this.touchAt !== undefined ? "touch" : "longPress");
  }

  protected onMenuSelected(id: string, closeOnSelect: boolean): void {
    if (closeOnSelect) {
      this.isOpenRequested = false;
      this.context.emit?.("select", id);
    } else {
      this.context.emit?.("selectOpen", id);
    }
  }

  protected onMenuDismissed(selected: boolean): void {
    this.isOpenRequested = false;
    if (!selected) {
      this.context.emit?.("close", null);
    }
  }

  private parsePoint(raw: ESObject): MobileMenuPoint | undefined {
    if (raw == null || typeof raw !== "object") {
      return undefined;
    }
    const candidate = raw as MobileMenuPoint;
    if (
      typeof candidate.x === "number" &&
      Number.isFinite(candidate.x) &&
      typeof candidate.y === "number" &&
      Number.isFinite(candidate.y)
    ) {
      return { x: candidate.x, y: candidate.y };
    }
    return undefined;
  }

  private computeAnchorOffset(): MobileMenuPoint | undefined {
    const at = this.touchAt;
    if (at === undefined || at.x === undefined || at.y === undefined) {
      return undefined;
    }
    try {
      const winPos = this.node.getPositionToWindow();
      const pxSize = this.node.getMeasuredSize();
      const widthVp = this.ui.px2vp(pxSize.width);
      const heightVp = this.ui.px2vp(pxSize.height);
      if (!Number.isFinite(widthVp) || !Number.isFinite(heightVp) || heightVp <= 64) {
        return undefined;
      }
      const localX = Math.max(0, Math.min(widthVp, at.x - winPos.x));
      const localY = Math.max(0, Math.min(heightVp, at.y - winPos.y));
      // `Placement.BottomLeft` anchors at `(winPos.x, winPos.y + heightVp)`; shift up
      // so tall triggers drop the menu right beneath the held touch point.
      return { x: localX, y: localY - heightVp + 4 };
    } catch {
      return undefined;
    }
  }

  updateProps(changes: MobileMenuProperty[]): void {
    if (this.closed) {
      return;
    }
    const prevOpen = this.isOpenRequested;
    const evicted: image.PixelMap[] = [];
    for (const change of changes) {
      const propName = change.name.startsWith("$") ? change.name.slice(1) : change.name;
      switch (propName) {
        case "items":
          this.items =
            change.removed || !Array.isArray(change.value)
              ? this.resolveMenuItems([], evicted)
              : this.resolveMenuItems(change.value as MobileMenuItemWire[], evicted);
          break;
        case "title":
          this.title =
            change.removed || typeof change.value !== "string" || change.value.length === 0
              ? undefined
              : change.value;
          break;
        case "disabled":
          this.disabled = !change.removed && change.value === true;
          if (this.disabled) {
            this.closePopup();
          }
          break;
        case "at":
          this.touchAt = change.removed ? undefined : this.parsePoint(change.value);
          break;
        case "open":
          this.isOpenRequested = !change.removed && change.value === true;
          break;
      }
    }
    this.releaseEvicted(evicted);

    if (this.isOpenRequested && !prevOpen) {
      if (!this.openPopup(this.computeAnchorOffset())) {
        this.isOpenRequested = false;
        this.context.emit?.("close", null);
      }
    } else if (!this.isOpenRequested && prevOpen) {
      this.closePopup();
    } else {
      this.refreshOpenPopup();
    }
  }

  dispose(): void {
    if (!this.closed) {
      this.disposeBase();
      this.builder.dispose();
    }
  }
}
