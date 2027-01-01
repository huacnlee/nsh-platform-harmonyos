import { common, Want } from "@kit.AbilityKit";
import { util } from "@kit.ArkTS";
import { image } from "@kit.ImageKit";
import notification from "@ohos.notificationManager";
import wantAgent from "@ohos.app.ability.wantAgent";
import preferences from "@ohos.data.preferences";
import {
  NotificationActionWire,
  NotificationReply,
  NotificationsDriver,
} from "../core/NshRuntimeTypes";

export { NotificationReply };

const PREFS_NAME = "nsh-notifications";
const PARAM_ID = "nsh.notification";
const PARAM_ACTION = "nsh.notificationAction";
const PARAM_MARK = "nsh.notificationMark";
const MAX_ACTION_BUTTONS = 2;
const MAX_POSITIVE_INT32 = 0x7fffffff;
const MAX_PREF_KEY_BYTES = 1024;
const ERR_NOTIFICATION_DISABLED = 1600004;
const ERR_NOTIFICATION_SLOT_DISABLED = 1600005;
const ERR_NOTIFICATION_NOT_FOUND = 1600007;
const ERR_NOTIFICATION_NO_PERMISSION = 1600014;
const ERR_NOTIFICATION_PERMISSION_SETTINGS = 1600020;

interface NotificationErrorCarrier {
  code?: number;
  message?: string;
}

function extractNotificationErrorCode(error: Object | undefined | null): number | undefined {
  if (error === undefined || error === null || typeof error !== "object") {
    return undefined;
  }
  const code = (error as NotificationErrorCarrier).code;
  return typeof code === "number" && Number.isFinite(code) ? Math.trunc(code) : undefined;
}

function isNotificationSuppressedError(error: Object | undefined | null): boolean {
  const code = extractNotificationErrorCode(error);
  if (
    code === ERR_NOTIFICATION_DISABLED ||
    code === ERR_NOTIFICATION_SLOT_DISABLED ||
    code === ERR_NOTIFICATION_NO_PERMISSION ||
    code === ERR_NOTIFICATION_PERMISSION_SETTINGS
  ) {
    return true;
  }
  const text = error === undefined || error === null ? "" : String(error);
  return text.includes("Notification disabled") || text.includes("Notification slot disabled");
}

interface PendingNotificationPress {
  id: string;
  action?: string;
}

const pendingByContext: Map<common.UIAbilityContext, PendingNotificationPress[]> = new Map();
const pendingByAbility: Map<string, PendingNotificationPress[]> = new Map();
const instancesByContext: Map<common.UIAbilityContext, NativeNotifications[]> = new Map();
const instancesByAbility: Map<string, NativeNotifications[]> = new Map();
let cachedMark: string | undefined = undefined;

function readStoredMark(context?: common.UIAbilityContext): string | undefined {
  if (cachedMark !== undefined && cachedMark.length > 0) {
    return cachedMark;
  }
  if (context === undefined) {
    return undefined;
  }
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    const existing = store.getSync("mark", "") as string;
    if (typeof existing === "string" && existing.length > 0) {
      cachedMark = existing;
      return existing;
    }
  } catch {}
  return undefined;
}

function getOrInitMark(context?: common.UIAbilityContext): string | undefined {
  const existing = readStoredMark(context);
  if (existing !== undefined) {
    return existing;
  }
  if (context === undefined) {
    return undefined;
  }
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    const mark = util.generateRandomUUID(true);
    store.putSync("mark", mark);
    store.flush().catch((): void => {});
    cachedMark = mark;
    return mark;
  } catch {
    return undefined;
  }
}

function fnv1a64Hex(input: string): string {
  let hi = 0xcbf29ce4;
  let lo = 0x84222325;
  for (let i = 0; i < input.length; i++) {
    const code = input.charCodeAt(i);
    lo ^= code & 0xff;
    lo = Math.imul(lo, 0x01000193) >>> 0;
    hi ^= (code >>> 8) & 0xff;
    hi = Math.imul(hi, 0x01000193) >>> 0;
  }
  return `${hi.toString(16).padStart(8, "0")}${lo.toString(16).padStart(8, "0")}`;
}

function utf8ByteLength(text: string): number {
  let bytes = 0;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code < 0x80) {
      bytes += 1;
    } else if (code < 0x800) {
      bytes += 2;
    } else if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
      const next = text.charCodeAt(i + 1);
      if (next >= 0xdc00 && next <= 0xdfff) {
        bytes += 4;
        i += 1;
      } else {
        bytes += 3;
      }
    } else {
      bytes += 3;
    }
  }
  return bytes;
}

function prefNotificationIdKey(name: string): string {
  const direct = `id:${name}`;
  return utf8ByteLength(direct) <= MAX_PREF_KEY_BYTES ? direct : `idh:${fnv1a64Hex(name)}`;
}

function prefNotificationMarkedKey(name: string): string {
  const direct = `mk:${name}`;
  return utf8ByteLength(direct) <= MAX_PREF_KEY_BYTES ? direct : `mkh:${fnv1a64Hex(name)}`;
}

function lookupNotificationId(context: common.UIAbilityContext, name: string): number {
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    const id = store.getSync(prefNotificationIdKey(name), 0) as number;
    return typeof id === "number" && id > 0 ? id : 0;
  } catch {
    return 0;
  }
}

function isNotificationMarked(context: common.UIAbilityContext, name: string): boolean {
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    return store.getSync(prefNotificationMarkedKey(name), false) === true;
  } catch {
    return false;
  }
}

function isLegacyCleared(context: common.UIAbilityContext): boolean {
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    return store.getSync("legacyCleared", false) === true;
  } catch {
    return false;
  }
}

function setNotificationMarked(context: common.UIAbilityContext, name: string): void {
  try {
    const store = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    store.putSync(prefNotificationMarkedKey(name), true);
    store.flush().catch((): void => {});
  } catch {}
}

function pickReceiver(list: NativeNotifications[] | undefined): NativeNotifications | undefined {
  if (!list || list.length === 0) {
    return undefined;
  }
  // Prefer the newest instance actively listening, else the newest live instance.
  for (let i = list.length - 1; i >= 0; i--) {
    if (list[i].hasListener()) {
      return list[i];
    }
  }
  return list[list.length - 1];
}

function enqueuePending<K>(
  map: Map<K, PendingNotificationPress[]>,
  key: K,
  press: PendingNotificationPress,
): void {
  const queued = map.get(key) ?? [];
  queued.push(press);
  map.set(key, queued);
}

function pressReply(press: PendingNotificationPress): NotificationReply {
  if (press.action !== undefined) {
    return { pressed: press.id, action: press.action };
  }
  return { pressed: press.id };
}

/** Returns whether `want` carries an NSH local notification parameter. */
export function isNotificationWant(want: Want): boolean {
  const id = want.parameters?.[PARAM_ID];
  return typeof id === "string" && id.length > 0;
}

/** Forward the Ability's onCreate/onNewWant before loading its content. */
export function onNotificationWant(want: Want, context?: common.UIAbilityContext): boolean {
  const params = want.parameters;
  if (!params) {
    return false;
  }
  const name = params[PARAM_ID];
  const rawAction = params[PARAM_ACTION];
  const rawMark = params[PARAM_MARK];
  // Consume notification parameters on first read so Ability recreation never replays them (#7811).
  params[PARAM_ID] = "";
  params[PARAM_ACTION] = "";
  params[PARAM_MARK] = "";
  if (typeof name !== "string" || name.length === 0) {
    return false;
  }
  const expectedMark = readStoredMark(context);
  if (typeof rawMark === "string" && rawMark.length > 0) {
    if (expectedMark === undefined || rawMark !== expectedMark) {
      return false;
    }
  } else if (rawMark === undefined) {
    // Allow a one-shot tap for notifications published prior to 0.12.0 (before
    // `nsh.notificationMark` and action buttons existed) whose ID is already
    // persisted and unmarked.
    if (
      context === undefined ||
      (typeof rawAction === "string" && rawAction.length > 0) ||
      isLegacyCleared(context) ||
      lookupNotificationId(context, name) <= 0 ||
      isNotificationMarked(context, name)
    ) {
      return false;
    }
    setNotificationMarked(context, name);
  } else {
    return false;
  }
  const action = typeof rawAction === "string" && rawAction.length > 0 ? rawAction : undefined;
  const press: PendingNotificationPress = action !== undefined ? { id: name, action } : { id: name };
  if (action !== undefined && context !== undefined) {
    const id = lookupNotificationId(context, name);
    if (id > 0) {
      notification.cancel(id, name).catch((): void => {});
    }
  }
  if (context !== undefined) {
    const target = pickReceiver(instancesByContext.get(context));
    if (target) {
      target.deliver(press);
    } else {
      enqueuePending(pendingByContext, context, press);
    }
    try {
      context.eventHub.emit("nsh.notificationPress");
    } catch {}
    return true;
  }
  const ability = want.abilityName ?? "";
  const target = pickReceiver(instancesByAbility.get(ability));
  if (target) {
    target.deliver(press);
  } else {
    enqueuePending(pendingByAbility, ability, press);
  }
  return true;
}

export class NativeNotifications implements NotificationsDriver {
  private readonly context: common.UIAbilityContext;
  private readonly abilityName: string;
  private readonly settings: preferences.Preferences;
  private readonly mark: string;
  private queue: Promise<void> = Promise.resolve();
  private listener?: (reply: NotificationReply) => void;

  private enqueue<T>(work: () => Promise<T>): Promise<T> {
    const next = this.queue.then(work, work);
    this.queue = next.then(
      (): void => {},
      (): void => {},
    );
    return next;
  }

  static isNotificationWant(want: Want): boolean {
    return isNotificationWant(want);
  }

  static onNotificationWant(want: Want, context?: common.UIAbilityContext): boolean {
    return onNotificationWant(want, context);
  }

  hasListener(): boolean {
    return this.listener !== undefined;
  }

  deliver(press: PendingNotificationPress): void {
    if (this.listener) {
      this.listener(pressReply(press));
    } else {
      enqueuePending(pendingByContext, this.context, press);
    }
  }

  constructor(context: common.UIAbilityContext) {
    this.context = context;
    this.abilityName = context.abilityInfo?.name ?? "";
    this.settings = preferences.getPreferencesSync(context, { name: PREFS_NAME });
    this.mark = getOrInitMark(context) ?? util.generateRandomUUID(true);
    const ctxList = instancesByContext.get(context) ?? [];
    ctxList.push(this);
    instancesByContext.set(context, ctxList);
    const nameList = instancesByAbility.get(this.abilityName) ?? [];
    nameList.push(this);
    instancesByAbility.set(this.abilityName, nameList);
  }

  async permission(ask: boolean): Promise<NotificationReply> {
    if (await notification.isNotificationEnabled()) {
      return { permission: "granted" };
    }
    if (ask) {
      this.settings.putSync("asked", true);
      await this.settings.flush();
      try {
        await notification.requestEnableNotification(this.context);
      } catch {}
    }
    return {
      permission: (await notification.isNotificationEnabled())
        ? "granted"
        : this.settings.getSync("asked", false)
          ? "denied"
          : "default",
    };
  }

  async show(
    name: string,
    title: string,
    body: string,
    silent: boolean = false,
    actions?: NotificationActionWire[],
    iconRgba?: Uint8Array,
    iconWidth?: number,
    iconHeight?: number,
  ): Promise<NotificationReply> {
    return this.enqueue(async (): Promise<NotificationReply> => {
      try {
        const enabled = await notification.isNotificationEnabled();
        if (!enabled) {
          return { shown: false };
        }
      } catch (error) {
        if (isNotificationSuppressedError(error as Object)) {
          return { shown: false };
        }
        throw error instanceof Error ? error : new Error(String(error));
      }
      const numId = this.id(name);
      const bodyParams: Record<string, Object> = {};
      bodyParams[PARAM_ID] = name;
      bodyParams[PARAM_MARK] = this.mark;
      const agent = await wantAgent.getWantAgent({
        wants: [
          {
            bundleName: this.context.abilityInfo.bundleName,
            abilityName: this.context.abilityInfo.name,
            parameters: bodyParams,
          },
        ],
        operationType: wantAgent.OperationType.START_ABILITY,
        requestCode: this.wantRequestCode(`${numId}:b`),
        wantAgentFlags: [wantAgent.WantAgentFlags.UPDATE_PRESENT_FLAG],
      });

      const actionButtons: notification.NotificationActionButton[] = [];
      if (actions && actions.length > 0) {
        const limit = Math.min(actions.length, MAX_ACTION_BUTTONS);
        for (let i = 0; i < limit; i++) {
          const action = actions[i];
          if (!action.id || !action.label) {
            continue;
          }
          const buttonParams: Record<string, Object> = {};
          buttonParams[PARAM_ID] = name;
          buttonParams[PARAM_ACTION] = action.id;
          buttonParams[PARAM_MARK] = this.mark;
          const buttonAgent = await wantAgent.getWantAgent({
            wants: [
              {
                bundleName: this.context.abilityInfo.bundleName,
                abilityName: this.context.abilityInfo.name,
                parameters: buttonParams,
              },
            ],
            operationType: wantAgent.OperationType.START_ABILITY,
            requestCode: this.wantRequestCode(`${numId}:a:${i}`),
            wantAgentFlags: [wantAgent.WantAgentFlags.UPDATE_PRESENT_FLAG],
          });
          actionButtons.push({
            title: action.label,
            wantAgent: buttonAgent,
          });
        }
      }

      let largeIcon: image.PixelMap | undefined = undefined;
      if (
        iconRgba !== undefined &&
        iconWidth !== undefined &&
        iconHeight !== undefined &&
        iconWidth > 0 &&
        iconHeight > 0 &&
        iconRgba.byteLength === iconWidth * iconHeight * 4
      ) {
        try {
          const buffer = iconRgba.buffer.slice(
            iconRgba.byteOffset,
            iconRgba.byteOffset + iconRgba.byteLength,
          );
          largeIcon = await image.createPixelMap(buffer, {
            size: { width: iconWidth, height: iconHeight },
            srcPixelFormat: image.PixelMapFormat.RGBA_8888,
            pixelFormat: image.PixelMapFormat.RGBA_8888,
            alphaType: image.AlphaType.PREMUL,
            editable: false,
          });
        } catch (error) {
          console.warn(`[NSH] notification largeIcon creation failed: ${String(error)}`);
        }
      }

      const request: notification.NotificationRequest = {
        id: numId,
        label: name,
        // API 20 OTHER_TYPES is LEVEL_MIN: no status bar icon, banner, or sound.
        // Silent is quieter than iOS/Android, which still show an icon. Per-notification
        // notificationFlags can mute a visible slot only when writable at API 23.
        notificationSlotType: silent
          ? notification.SlotType.OTHER_TYPES
          : notification.SlotType.SERVICE_INFORMATION,
        content: {
          notificationContentType: notification.ContentType.NOTIFICATION_CONTENT_BASIC_TEXT,
          normal: { title, text: body.length > 0 ? body : "\u200B" },
        },
        wantAgent: agent,
      };
      if (actionButtons.length > 0) {
        request.actionButtons = actionButtons;
      }
      if (largeIcon !== undefined) {
        request.largeIcon = largeIcon;
      }

      try {
        await notification.publish(request);
      } catch (error) {
        if (isNotificationSuppressedError(error as Object)) {
          return { shown: false };
        }
        throw error instanceof Error ? error : new Error(String(error));
      } finally {
        if (largeIcon !== undefined) {
          try {
            await largeIcon.release();
          } catch {}
        }
      }
      const markedKey = prefNotificationMarkedKey(name);
      if (this.settings.getSync(markedKey, false) !== true) {
        this.settings.putSync(markedKey, true);
        this.settings.flush().catch((): void => {});
      }
      return { shown: true };
    });
  }

  private allocatePositive31(key: string, counterKey: string): number {
    const old = this.settings.getSync(key, 0) as number;
    if (typeof old === "number" && old > 0 && old <= MAX_POSITIVE_INT32) {
      return old;
    }
    const prev = this.settings.getSync(counterKey, 0) as number;
    const next = prev >= MAX_POSITIVE_INT32 || prev < 0 ? 1 : prev + 1;
    this.settings.putSync(key, next);
    this.settings.putSync(counterKey, next);
    this.settings.flush().catch((): void => {});
    return next;
  }

  private id(name: string): number {
    // A persisted allocation keeps replacement/cancel and cold starts identical,
    // including distinct application IDs whose hashes would collide.
    const idKey = prefNotificationIdKey(name);
    const existing = this.settings.getSync(idKey, 0) as number;
    const numId = this.allocatePositive31(idKey, "next");
    if (!(typeof existing === "number" && existing > 0 && existing <= MAX_POSITIVE_INT32)) {
      // Newly allocated 0.12+ IDs are never pre-upgrade notifications, even if
      // the subsequent publish call is suppressed (e.g. 1600005).
      this.settings.putSync(prefNotificationMarkedKey(name), true);
      this.settings.flush().catch((): void => {});
    }
    return numId;
  }

  private wantRequestCode(slot: string): number {
    // Distinct collision-free positive 31-bit WantAgent request codes keyed by
    // bounded numeric notification ID and slot (`rc:${numId}:b` / `rc:${numId}:a:${i}`)
    // so preferences keys stay well under HarmonyOS's 1,024-byte limit (#8976).
    return this.allocatePositive31(`rc:${slot}`, "nextReqCode");
  }

  async cancel(name: string): Promise<void> {
    await this.enqueue(async (): Promise<void> => {
      const existingId = this.settings.getSync(prefNotificationIdKey(name), 0) as number;
      if (!(typeof existingId === "number" && existingId > 0)) {
        return;
      }
      const markedKey = prefNotificationMarkedKey(name);
      if (this.settings.getSync(markedKey, false) !== true) {
        this.settings.putSync(markedKey, true);
        this.settings.flush().catch((): void => {});
      }
      try {
        await notification.cancel(existingId, name);
      } catch (error) {
        if (extractNotificationErrorCode(error as Object) !== ERR_NOTIFICATION_NOT_FOUND) {
          throw error instanceof Error ? error : new Error(String(error));
        }
      }
    });
  }

  async cancelAll(): Promise<void> {
    await this.enqueue(async (): Promise<void> => {
      await notification.cancelAll();
      this.settings.putSync("legacyCleared", true);
      await this.settings.flush();
    });
  }

  async badge(count: number): Promise<void> {
    await notification.setBadgeNumber(count);
  }

  listen(listener?: (reply: NotificationReply) => void): void {
    this.listener = listener;
    if (listener) {
      const ctxQueued = pendingByContext.get(this.context) ?? [];
      pendingByContext.delete(this.context);
      for (let i = 0; i < ctxQueued.length; i++) {
        listener(pressReply(ctxQueued[i]));
      }
      const nameQueued = pendingByAbility.get(this.abilityName) ?? [];
      pendingByAbility.delete(this.abilityName);
      for (let i = 0; i < nameQueued.length; i++) {
        listener(pressReply(nameQueued[i]));
      }
    }
  }

  close(): void {
    this.listener = undefined;
    const ctxList = instancesByContext.get(this.context);
    if (ctxList) {
      const idx = ctxList.indexOf(this);
      if (idx >= 0) {
        ctxList.splice(idx, 1);
      }
      if (ctxList.length === 0) {
        instancesByContext.delete(this.context);
        pendingByContext.delete(this.context);
      }
    }
    const nameList = instancesByAbility.get(this.abilityName);
    if (nameList) {
      const idx = nameList.indexOf(this);
      if (idx >= 0) {
        nameList.splice(idx, 1);
      }
      if (nameList.length === 0) {
        instancesByAbility.delete(this.abilityName);
      }
    }
  }
}
