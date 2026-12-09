import { BuilderNode, FrameNode } from "@ohos.arkui.node";
import { UIContext } from "@ohos.arkui.UIContext";
import image from "@ohos.multimedia.image";

export interface TabSvgIcon {
  width: number;
  height: number;
  pixels: Uint8Array;
}

export interface TabBarContext {
  readonly name: string;
  size(width: number, height: number): void;
  valueChanged(value: ESObject): void;
  change(index: number): void;
  height(height: number): void;
  rasterizeSvg?(markup: string, maxPx: number): TabSvgIcon | null;
}

interface TabItemWire {
  title?: string;
  icon?: string;
  svg?: string;
  selectedIcon?: string;
  selectedSvg?: string;
  badge?: string;
}

interface TabItem {
  title: string;
  icon?: string;
  svg?: string;
  svgPixelMap?: image.PixelMap;
  selectedIcon?: string;
  selectedSvg?: string;
  selectedSvgPixelMap?: image.PixelMap;
  badge?: string;
}

interface TabProperty {
  name: string;
  value: ESObject;
  removed: boolean;
}

@ObservedV2
class TabSettings {
  @Trace items: TabItem[] = [];
  @Trace selected: number = 0;
  appHidden: boolean = false;
  pushHidden: boolean = false;
  @Trace hidden: boolean = false;
  @Trace tint?: string;
  @Trace colorMode: ThemeColorMode = ThemeColorMode.SYSTEM;
  readonly controller: TabsController;
  change: (index: number) => void;
  constructor(controller: TabsController, change: (index: number) => void) {
    this.controller = controller;
    this.change = change;
  }
}

function resolvedPixelMap(item: TabItem, selected: boolean): image.PixelMap | undefined {
  if (selected) {
    if (item.selectedSvgPixelMap !== undefined) {
      return item.selectedSvgPixelMap;
    }
    if (item.selectedIcon !== undefined && item.selectedIcon.length > 0) {
      return undefined;
    }
  }
  return item.svgPixelMap;
}

function resolvedSymbol(item: TabItem, selected: boolean): string | undefined {
  if (selected) {
    if (item.selectedSvgPixelMap !== undefined) {
      return undefined;
    }
    if (item.selectedIcon !== undefined && item.selectedIcon.length > 0) {
      return item.selectedIcon;
    }
  }
  if (item.svgPixelMap !== undefined) {
    return undefined;
  }
  return item.icon !== undefined && item.icon.length > 0 ? item.icon : undefined;
}

function hasResolvedIcon(item: TabItem, selected: boolean): boolean {
  return resolvedPixelMap(item, selected) !== undefined || resolvedSymbol(item, selected) !== undefined;
}

@Builder
function tabIcon(item: TabItem, selected: boolean, tint?: string) {
  if (resolvedPixelMap(item, selected) !== undefined) {
    Image(resolvedPixelMap(item, selected)!)
      .width(24)
      .height(24)
      .objectFit(ImageFit.Contain)
      .renderMode(ImageRenderMode.Template)
      .fillColor(
        selected ? (tint ?? $r("sys.color.icon_emphasize")) : $r("sys.color.icon_secondary"),
      );
  } else if (resolvedSymbol(item, selected) !== undefined) {
    Image(resolvedSymbol(item, selected)!)
      .width(24)
      .height(24)
      .objectFit(ImageFit.Contain)
      .fillColor(
        selected ? (tint ?? $r("sys.color.icon_emphasize")) : $r("sys.color.icon_secondary"),
      );
  }
}

@Builder
function tabBadge(item: TabItem, selected: boolean, tint?: string) {
  if (hasResolvedIcon(item, selected)) {
    tabIcon(item, selected, tint);
  } else {
    Text(item.title)
      .fontSize(12)
      .fontWeight(selected ? FontWeight.Medium : FontWeight.Regular)
      .fontColor(
        selected ? (tint ?? $r("sys.color.font_emphasize")) : $r("sys.color.font_secondary"),
      )
      .maxLines(1)
      .textOverflow({ overflow: TextOverflow.Ellipsis })
      .padding({
        left: item.badge !== undefined && item.badge.length > 0 ? 16 : 10,
        right: item.badge !== undefined && item.badge.length > 0 ? 16 : 10,
        top: 4,
        bottom: 4,
      });
  }
}

@ComponentV2
struct NativeTabBarView {
  @Require @Param settings: TabSettings;

  @Builder
  private tabBarItemView(item: TabItem, index: number) {
    Column({ space: 4 }) {
      if (item.badge !== undefined) {
        Badge({
          value: item.badge,
          position: BadgePosition.RightTop,
          style:
            item.badge.length === 0
              ? {
                  badgeSize: 6,
                  badgeColor: $r("sys.color.warning"),
                }
              : {
                  badgeSize: 15,
                  fontSize: 9,
                  fontWeight: FontWeight.Medium,
                  color: $r("sys.color.font_on_primary"),
                  badgeColor: $r("sys.color.warning"),
                },
        }) {
          tabBadge(item, this.settings.selected === index, this.settings.tint);
        };
      } else if (hasResolvedIcon(item, this.settings.selected === index)) {
        tabIcon(item, this.settings.selected === index, this.settings.tint);
      }
      if (hasResolvedIcon(item, this.settings.selected === index) || item.badge === undefined) {
        Text(item.title)
          .fontSize(hasResolvedIcon(item, this.settings.selected === index) ? 10 : 12)
          .fontWeight(this.settings.selected === index ? FontWeight.Medium : FontWeight.Regular)
          .fontColor(
            this.settings.selected === index
              ? (this.settings.tint ?? $r("sys.color.font_emphasize"))
              : $r("sys.color.font_secondary"),
          )
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis });
      }
    }
    .width("100%")
    .constraintSize({ minHeight: 56 })
    .padding({ top: 4, bottom: 4 })
    .justifyContent(FlexAlign.Center)
    .alignItems(HorizontalAlign.Center)
    .accessibilityText(
      item.badge !== undefined && item.badge.length > 0 ? `${item.title}, ${item.badge}` : item.title,
    );
  }

  build() {
    WithTheme({ colorMode: this.settings.colorMode }) {
      Tabs({
        barPosition: BarPosition.End,
        index: this.settings.selected,
        controller: this.settings.controller,
      }) {
        ForEach(
          this.settings.items,
          (item: TabItem, index: number) => {
            TabContent() {
              Column()
            }.tabBar(this.tabBarItemView(item, index));
          },
          (item: TabItem, index: number): string =>
            `${index}:${item.title}:${item.icon ?? ""}:${item.svg ?? ""}:${item.selectedIcon ?? ""}:${item.selectedSvg ?? ""}:${item.badge ?? ""}`,
        )
      }
      .barMode(BarMode.Fixed)
      .barHeight(56)
      .barBackgroundBlurStyle(BlurStyle.COMPONENT_THICK, { colorMode: this.settings.colorMode })
      .divider({ strokeWidth: "1px", color: $r("sys.color.comp_divider") })
      .width("100%")
      .height(this.settings.hidden ? 0 : 56)
      .visibility(this.settings.hidden ? Visibility.None : Visibility.Visible)
      .scrollable(false)
      .onChange(this.settings.change)
    };
  }
}

@Builder
function tabBar(settings: TabSettings) {
  NativeTabBarView({ settings });
}

export class NativeTabBar {
  readonly node: FrameNode;
  private readonly ui: UIContext;
  private readonly builder: BuilderNode<[TabSettings]>;
  private readonly controller: TabsController = new TabsController();
  private readonly context: TabBarContext;
  private readonly mounted?: Set<NativeTabBar>;
  private readonly svgCache: Map<string, image.PixelMap | null> = new Map();
  private settings: TabSettings;
  private closed: boolean = false;
  constructor(
    ui: UIContext,
    context: TabBarContext,
    mounted?: Set<NativeTabBar>,
    colorMode: ThemeColorMode = ThemeColorMode.SYSTEM,
  ) {
    this.ui = ui;
    this.context = context;
    this.mounted = mounted;
    this.settings = new TabSettings(this.controller, (index: number) => {
      if (!this.closed && index !== this.settings.selected) {
        this.settings.selected = index;
        context.change(index);
      }
    });
    this.settings.colorMode = colorMode;
    this.builder = new BuilderNode<[TabSettings]>(ui);
    this.builder.build(wrapBuilder(tabBar), this.settings);
    this.node = this.builder.getFrameNode()!;
    this.mounted?.add(this);
    context.height(56);
  }
  private iconPixelSize(): number {
    try {
      const px = Math.round(this.ui.vp2px(24));
      if (Number.isFinite(px) && px >= 24) {
        return Math.min(256, px);
      }
    } catch {}
    return 72;
  }
  private rasterizeSvg(markup: string): image.PixelMap | undefined {
    const existing = this.svgCache.get(markup);
    if (existing !== undefined) {
      return existing ?? undefined;
    }
    if (!this.context.rasterizeSvg) {
      this.svgCache.set(markup, null);
      return undefined;
    }
    try {
      const raster = this.context.rasterizeSvg(markup, this.iconPixelSize());
      if (!raster || raster.width <= 0 || raster.height <= 0 || raster.pixels.byteLength === 0) {
        this.svgCache.set(markup, null);
        return undefined;
      }
      const buffer = raster.pixels.buffer.slice(
        raster.pixels.byteOffset,
        raster.pixels.byteOffset + raster.pixels.byteLength,
      );
      const opts: image.InitializationOptions = {
        size: { width: raster.width, height: raster.height },
        srcPixelFormat: image.PixelMapFormat.RGBA_8888,
        pixelFormat: image.PixelMapFormat.RGBA_8888,
        alphaType: image.AlphaType.PREMUL,
      };
      const pixelMap = image.createPixelMapSync(buffer, opts);
      this.svgCache.set(markup, pixelMap);
      return pixelMap;
    } catch (error) {
      console.warn(`[NSH] tab bar SVG rasterization failed: ${String(error)}`);
      this.svgCache.set(markup, null);
      return undefined;
    }
  }
  private resolveItems(raw: TabItemWire[], evicted: image.PixelMap[]): TabItem[] {
    const keep: Set<string> = new Set();
    const resolved: TabItem[] = [];
    for (const item of raw) {
      const svg = typeof item.svg === "string" && item.svg.length > 0 ? item.svg : undefined;
      const selectedSvg =
        typeof item.selectedSvg === "string" && item.selectedSvg.length > 0
          ? item.selectedSvg
          : undefined;
      if (svg !== undefined) {
        keep.add(svg);
      }
      if (selectedSvg !== undefined) {
        keep.add(selectedSvg);
      }
      resolved.push({
        title: typeof item.title === "string" ? item.title : "",
        icon: typeof item.icon === "string" && item.icon.length > 0 ? item.icon : undefined,
        svg,
        svgPixelMap: svg !== undefined ? this.rasterizeSvg(svg) : undefined,
        selectedIcon:
          typeof item.selectedIcon === "string" && item.selectedIcon.length > 0
            ? item.selectedIcon
            : undefined,
        selectedSvg,
        selectedSvgPixelMap:
          selectedSvg !== undefined ? this.rasterizeSvg(selectedSvg) : undefined,
        badge: typeof item.badge === "string" ? item.badge : undefined,
      });
    }
    this.svgCache.forEach((pixelMap: image.PixelMap | null, key: string): void => {
      if (!keep.has(key)) {
        this.svgCache.delete(key);
        if (pixelMap !== null) {
          evicted.push(pixelMap);
        }
      }
    });
    return resolved;
  }
  setColorMode(colorMode: ThemeColorMode): void {
    if (this.closed || this.settings.colorMode === colorMode) {
      return;
    }
    this.settings.colorMode = colorMode;
  }
  refresh(): void {
    if (this.closed) {
      return;
    }
    this.builder.updateConfiguration();
  }
  updateProps(changes: TabProperty[]): void {
    if (this.closed) {
      return;
    }
    const prevSelected = this.settings.selected;
    const prevHidden = this.settings.hidden;
    const evicted: image.PixelMap[] = [];
    for (const change of changes) {
      const propName = change.name.startsWith("$") ? change.name.slice(1) : change.name;
      switch (propName) {
        case "items":
          this.settings.items =
            change.removed || !Array.isArray(change.value)
              ? this.resolveItems([], evicted)
              : this.resolveItems(change.value as TabItemWire[], evicted);
          break;
        case "selectedIndex":
          this.settings.selected = change.removed ? 0 : (change.value as number);
          break;
        case "hidden":
          this.settings.appHidden = !change.removed && (change.value as boolean);
          break;
        case "pushHidden":
          this.settings.pushHidden = !change.removed && (change.value as boolean);
          break;
        case "tint":
          this.settings.tint =
            change.removed || change.value == null ? undefined : (change.value as string);
          break;
      }
    }
    this.settings.hidden = this.settings.appHidden || this.settings.pushHidden;
    if (this.settings.selected !== prevSelected) {
      try {
        this.controller.changeIndex(this.settings.selected);
      } catch {}
    }
    if (this.settings.hidden !== prevHidden) {
      this.context.height(this.settings.hidden ? 0 : 56);
    }
    if (evicted.length > 0) {
      setTimeout((): void => {
        for (const pixelMap of evicted) {
          pixelMap.release().catch((): void => {});
        }
      }, 0);
    }
  }
  dispose(): void {
    if (!this.closed) {
      this.closed = true;
      this.mounted?.delete(this);
      this.builder.dispose();
      this.svgCache.forEach((pixelMap: image.PixelMap | null): void => {
        if (pixelMap !== null) {
          pixelMap.release().catch((): void => {});
        }
      });
      this.svgCache.clear();
    }
  }
}
