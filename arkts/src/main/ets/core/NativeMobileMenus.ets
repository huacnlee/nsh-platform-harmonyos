import { drawing } from "@kit.ArkGraphics2D";
import { BuilderNode, ComponentContent, FrameNode } from "@ohos.arkui.node";
import { UIContext } from "@ohos.arkui.UIContext";
import image from "@ohos.multimedia.image";
import {
  colorFilterForArgb,
  rasterizeSvgPixelMap,
  resolveSystemThemeColor,
  TabBarContext,
} from "./NativeTabBar";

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
  items?: MobileMenuItemWire[];
  inline?: boolean;
  singleSelection?: boolean;
}

interface MobileMenuItem {
  id: string;
  label: string;
  svgPixelMap?: image.PixelMap;
  checked?: boolean;
  disabled: boolean;
  destructive: boolean;
  items: MobileMenuItem[];
  inline: boolean;
}

interface MobileMenuPoint {
  x?: number;
  y?: number;
}

interface MobileMenuContentParams {
  ui: UIContext;
  title?: string;
  items: MobileMenuItem[];
  colorMode: ThemeColorMode;
  onSelect: (id: string) => void;
}

interface MobileMenuLease {
  generation: number;
  content: ComponentContent<MobileMenuContentParams>;
  opening: Promise<void>;
  closed: boolean;
  selected: boolean;
  disappeared: boolean;
}

export interface MobileMenuHost {
  setColorMode(colorMode: ThemeColorMode): void;
  refresh(): void;
  dispose(): void;
}

function flattenMenuGroups(items: MobileMenuItem[]): MobileMenuItem[][] {
  const groups: MobileMenuItem[][] = [];
  let current: MobileMenuItem[] = [];
  const flush = (): void => {
    if (current.length > 0) {
      groups.push(current);
      current = [];
    }
  };
  for (const item of items) {
    if (item.inline && item.items.length > 0) {
      flush();
      const nested = flattenMenuGroups(item.items);
      for (const group of nested) {
        if (group.length > 0) {
          groups.push(group);
        }
      }
    } else {
      current.push(item);
    }
  }
  flush();
  return groups;
}

function menuItemKey(item: MobileMenuItem, index: number): string {
  return `${index}:${item.id}:${item.label}:${item.checked === true ? 1 : item.checked === false ? 0 : -1}:${item.disabled ? 1 : 0}:${item.destructive ? 1 : 0}:${item.items.length}`;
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
    resolveSystemThemeColor(ui, colorMode, $r("sys.color.icon_secondary"), 0x99000000, 0x99ffffff),
  );
}

@ComponentV2
struct MobileMenuSubView {
  @Require @Param ui: UIContext;
  @Param title?: string = undefined;
  @Require @Param items: MobileMenuItem[];
  @Require @Param colorMode: ThemeColorMode;
  @Require @Param onSelect: (id: string) => void;

  @Builder
  private subMenuBuilder(children: MobileMenuItem[]) {
    MobileMenuSubView({
      ui: this.ui,
      items: children,
      colorMode: this.colorMode,
      onSelect: this.onSelect,
    });
  }

  @Builder
  private customIconRow(item: MobileMenuItem) {
    Row({ space: 10 }) {
      if (item.svgPixelMap !== undefined) {
        Image(item.svgPixelMap)
          .width(18)
          .height(18)
          .objectFit(ImageFit.Contain)
          .colorFilter(resolveMenuIconFilter(this.ui, this.colorMode, item.destructive));
      }
      Text(item.label)
        .fontSize(16)
        .fontColor(item.destructive ? $r("sys.color.warning") : $r("sys.color.font_primary"))
        .maxLines(1)
        .textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1);
      if (item.checked === true) {
        Text("✓")
          .fontSize(15)
          .fontWeight(FontWeight.Medium)
          .fontColor($r("sys.color.font_emphasize"));
      }
    }
    .width("100%")
    .padding({ left: 12, right: 12, top: 10, bottom: 10 })
    .alignItems(VerticalAlign.Center);
  }

  build() {
    Menu() {
      if (this.title !== undefined && this.title.length > 0) {
        MenuItem({ content: this.title })
          .enabled(false)
          .contentFont({ size: 13, weight: FontWeight.Medium })
          .contentFontColor($r("sys.color.font_secondary"));
      }
      ForEach(
        flattenMenuGroups(this.items),
        (group: MobileMenuItem[], groupIndex: number) => {
          MenuItemGroup() {
            ForEach(
              group,
              (item: MobileMenuItem, index: number) => {
                if (item.items.length > 0) {
                  MenuItem({
                    content: item.label,
                    builder: !item.disabled
                      ? (): void => {
                          this.subMenuBuilder(item.items);
                        }
                      : undefined,
                  }).enabled(!item.disabled);
                } else if (item.svgPixelMap !== undefined) {
                  MenuItem(this.customIconRow(item))
                    .enabled(!item.disabled)
                    .onClick((): void => {
                      if (!item.disabled) {
                        this.onSelect(item.id);
                      }
                    });
                } else if (item.destructive) {
                  MenuItem({ content: item.label })
                    .selected(item.checked === true)
                    .selectIcon(item.checked !== undefined)
                    .enabled(!item.disabled)
                    .contentFontColor($r("sys.color.warning"))
                    .onClick((): void => {
                      if (!item.disabled) {
                        this.onSelect(item.id);
                      }
                    });
                } else {
                  MenuItem({ content: item.label })
                    .selected(item.checked === true)
                    .selectIcon(item.checked !== undefined)
                    .enabled(!item.disabled)
                    .onClick((): void => {
                      if (!item.disabled) {
                        this.onSelect(item.id);
                      }
                    });
                }
              },
              (item: MobileMenuItem, index: number): string => menuItemKey(item, index),
            );
          };
        },
        (_group: MobileMenuItem[], groupIndex: number): string => `mg:${groupIndex}`,
      );
    };
  }
}

@Builder
function mobileMenuBuilder(params: MobileMenuContentParams) {
  WithTheme({ colorMode: params.colorMode }) {
    MobileMenuSubView({
      ui: params.ui,
      title: params.title,
      items: params.items,
      colorMode: params.colorMode,
      onSelect: params.onSelect,
    });
  };
}

@ObservedV2
class MenuButtonState {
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
      .width("100%")
      .height("100%")
      .backgroundColor(Color.Transparent)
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

@Builder
function contextMenuAnchorBuilder() {
  Stack()
    .width("100%")
    .height("100%")
    .backgroundColor(Color.Transparent)
    .hitTestBehavior(HitTestMode.None);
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
  protected abstract onMenuSelected(id: string): void;
  protected abstract onMenuDismissed(selected: boolean): void;

  private iconPixelSize(): number {
    try {
      const px = Math.round(this.ui.vp2px(18));
      if (Number.isFinite(px) && px >= 18) {
        return Math.min(128, px);
      }
    } catch {}
    return 54;
  }

  protected resolveMenuItems(
    raw: MobileMenuItemWire[],
    evicted: image.PixelMap[],
    keep: Set<string> = new Set(),
    isRoot: boolean = true,
  ): MobileMenuItem[] {
    const resolved: MobileMenuItem[] = [];
    const maxPx = this.iconPixelSize();
    for (const wire of raw) {
      const svg = typeof wire.svg === "string" && wire.svg.length > 0 ? wire.svg : undefined;
      if (svg !== undefined) {
        keep.add(svg);
      }
      const children = Array.isArray(wire.items)
        ? this.resolveMenuItems(wire.items, evicted, keep, false)
        : [];
      resolved.push({
        id: typeof wire.id === "string" ? wire.id : "",
        label: typeof wire.label === "string" ? wire.label : "",
        svgPixelMap:
          svg !== undefined
            ? rasterizeSvgPixelMap(this.context, svg, maxPx, this.svgCache)
            : undefined,
        checked: typeof wire.checked === "boolean" ? wire.checked : undefined,
        disabled: wire.disabled === true,
        destructive: wire.destructive === true,
        items: children,
        inline: wire.inline === true,
      });
    }
    if (isRoot) {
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
      {
        ui: this.ui,
        title: this.title,
        items: this.items,
        colorMode: this.colorMode,
        onSelect: (id: string): void => {
          const active = this.lease;
          if (this.closed || active === undefined || active.generation !== gen) {
            return;
          }
          active.selected = true;
          this.onMenuSelected(id);
          this.closeLease(active);
        },
      },
      { nestingBuilderSupported: true },
    );
    const lease: MobileMenuLease = {
      generation: gen,
      content,
      opening: Promise.resolve(),
      closed: false,
      selected: false,
      disappeared: false,
    };
    this.lease = lease;
    const options: MenuOptions = {
      placement: Placement.BottomLeft,
      offset:
        offset !== undefined && offset.x !== undefined && offset.y !== undefined
          ? { x: offset.x, y: offset.y }
          : undefined,
      showInSubWindow: false,
      backgroundBlurStyleOptions: { colorMode: this.colorMode },
      onDisappear: (): void => {
        lease.disappeared = true;
        const selected = lease.selected;
        if (this.lease === lease) {
          this.lease = undefined;
        }
        this.disposeLeaseContent(lease);
        if (!this.closed) {
          this.onMenuDismissed(selected);
        }
      },
    };
    try {
      lease.opening = this.ui.getPromptAction().openMenu(content, { id: uniqueId }, options);
      this.onMenuOpened();
      lease.opening.catch((error: Error): void => {
        lease.disappeared = true;
        console.warn(`[NSH] mobile menu open failed: ${String(error)}`);
        if (this.lease === lease) {
          this.lease = undefined;
        }
        this.disposeLeaseContent(lease);
        if (!this.closed) {
          this.onMenuDismissed(false);
        }
      });
      return true;
    } catch (error) {
      lease.disappeared = true;
      console.warn(`[NSH] mobile menu open threw: ${String(error)}`);
      if (this.lease === lease) {
        this.lease = undefined;
      }
      this.disposeLeaseContent(lease);
      return false;
    }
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
    lease.opening
      .then((): Promise<void> =>
        lease.disappeared
          ? Promise.resolve()
          : this.ui.getPromptAction().closeMenu(lease.content),
      )
      .catch((): void => {})
      .finally((): void => {
        this.disposeLeaseContent(lease);
      });
  }

  private disposeLeaseContent(lease: MobileMenuLease): void {
    if (!lease.closed) {
      lease.closed = true;
    }
    try {
      lease.content.dispose();
    } catch {}
  }

  setColorMode(colorMode: ThemeColorMode): void {
    if (this.closed || this.colorMode === colorMode) {
      return;
    }
    this.colorMode = colorMode;
  }

  refresh(): void {}

  protected disposeBase(): void {
    if (this.closed) {
      return;
    }
    this.closed = true;
    this.mounted?.delete(this);
    this.closePopup();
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

  protected anchorFrameNode(): FrameNode | null {
    return this.node;
  }

  protected onMenuOpened(): void {}

  protected onMenuSelected(id: string): void {
    this.context.emit?.("select", id);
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
  private readonly builder: BuilderNode<[]>;
  private isOpenRequested: boolean = false;

  constructor(
    ui: UIContext,
    context: TabBarContext,
    mounted?: Set<MobileMenuHost>,
    colorMode: ThemeColorMode = ThemeColorMode.SYSTEM,
  ) {
    super(ui, context, mounted, colorMode);
    this.builder = new BuilderNode<[]>(ui);
    this.builder.build(wrapBuilder(contextMenuAnchorBuilder));
    this.node = this.builder.getFrameNode()!;
  }

  protected anchorFrameNode(): FrameNode | null {
    return this.node;
  }

  protected onMenuOpened(): void {
    this.context.emit?.("open", "longPress");
  }

  protected onMenuSelected(id: string): void {
    this.isOpenRequested = false;
    this.context.emit?.("select", id);
  }

  protected onMenuDismissed(selected: boolean): void {
    this.isOpenRequested = false;
    if (!selected) {
      this.context.emit?.("close", null);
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
          break;
        case "open":
          this.isOpenRequested = !change.removed && change.value === true;
          break;
      }
    }
    this.releaseEvicted(evicted);

    if (this.isOpenRequested && !prevOpen) {
      // Let ArkUI finish mounting/laying out the anchor node if open arrives on first batch.
      if (!this.openPopup()) {
        this.isOpenRequested = false;
        this.context.emit?.("close", null);
      }
    } else if (!this.isOpenRequested && prevOpen) {
      this.closePopup();
    }
  }

  dispose(): void {
    if (!this.closed) {
      this.disposeBase();
      this.builder.dispose();
    }
  }
}
