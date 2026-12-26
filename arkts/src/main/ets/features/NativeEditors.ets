import { BuilderNode, ComponentContent, FrameNode } from "@ohos.arkui.node";
import { FrameCallback, UIContext } from "@ohos.arkui.UIContext";
import deviceInfo from "@ohos.deviceInfo";
import inputMethod from "@ohos.inputMethod";
import { KeyCode } from "@ohos.multimodalInput.keyCode";
import pasteboard from "@ohos.pasteboard";
import {
  closePastedFilesFds,
  ExtractedPasteData,
  extractPasteData,
} from "./NativeClipboard";
import {
  EditorAccessibility,
  EditorCommand,
  EditorEventPayload,
  EditorKeyEventPayload,
  EditorPlannedEdit,
  EditorReceipt,
  EditorSettings,
  EditorsDriver,
  isDesktopMenuOpen,
  onDesktopMenusClosed,
  MenuActionPayload,
  NshRuntimeContext,
  WebDownloadPayload,
  WebEventPayload,
} from "../core/NshRuntimeTypes";

export {
  EditorAccessibility,
  EditorCommand,
  EditorEventPayload,
  EditorKeyEventPayload,
  EditorPlannedEdit,
  EditorReceipt,
  EditorSettings,
  MenuActionPayload,
  NshRuntimeContext,
  WebDownloadPayload,
  WebEventPayload,
};

function hasClipboardData(): boolean {
  try {
    return pasteboard.getSystemPasteboard().hasDataSync();
  } catch {
    return true;
  }
}

function writeClipboardPlainText(text: string): void {
  try {
    const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
    pasteboard.getSystemPasteboard().setDataSync(data);
  } catch {}
}

function startClipboardRead(
  maxBytes?: number,
): Promise<ExtractedPasteData | undefined> | undefined {
  let dataPromise: Promise<pasteboard.PasteData>;
  try {
    dataPromise = pasteboard.getSystemPasteboard().getData();
  } catch {
    return undefined;
  }
  return dataPromise.then(
    async (data: pasteboard.PasteData): Promise<ExtractedPasteData | undefined> => {
      if (!data || data.getRecordCount() === 0) {
        return undefined;
      }
      try {
        return await extractPasteData(data, maxBytes);
      } catch {
        return undefined;
      }
    },
    (): undefined => undefined,
  );
}

@Component
struct EditMenuPasteControl {
  onPaste: () => void = (): void => {};

  build() {
    PasteButton({
      text: PasteDescription.PASTE,
      buttonType: ButtonType.Capsule,
    })
      .fontSize($r("sys.float.Body_M"))
      .fontColor($r("sys.color.font_primary"))
      .iconColor($r("sys.color.font_primary"))
      .fontWeight(FontWeight.Medium)
      .backgroundColor($r("sys.color.comp_background_primary"))
      .height(36)
      .padding({
        left: $r("sys.float.padding_level6"),
        right: $r("sys.float.padding_level6"),
        top: 0,
        bottom: 0,
      })
      .onClick((_event: ClickEvent, result: PasteButtonOnClickResult): void => {
        if (result === PasteButtonOnClickResult.SUCCESS) {
          this.onPaste();
        }
      });
  }
}

interface EditorStateAttribute {
  accessibilityStateDescription(description: string): CommonAttribute;
}
interface KeyEventLockState {
  isCapsLockOn?: boolean;
}
const inputTypes: Map<string, InputType> = new Map([
  ["normal", InputType.Normal],
  ["number", InputType.Number],
  ["decimal", InputType.NUMBER_DECIMAL],
  ["phone", InputType.PhoneNumber],
  ["email", InputType.Email],
  ["url", InputType.URL],
  ["password", InputType.Password],
  ["number-password", InputType.NUMBER_PASSWORD],
]);
const areaTypes: Map<string, TextAreaType> = new Map([
  ["normal", TextAreaType.NORMAL],
  ["number", TextAreaType.NUMBER],
  ["decimal", TextAreaType.NUMBER_DECIMAL],
  ["phone", TextAreaType.PHONE_NUMBER],
  ["email", TextAreaType.EMAIL],
  ["url", TextAreaType.URL],
]);
const enterTypes: Map<string, EnterKeyType> = new Map([
  ["go", EnterKeyType.Go],
  ["next", EnterKeyType.Next],
  ["search", EnterKeyType.Search],
  ["send", EnterKeyType.Send],
  ["newline", EnterKeyType.NEW_LINE],
  ["done", EnterKeyType.Done],
]);
const contentTypes: Map<string, ContentType> = new Map([
  ["username", ContentType.USER_NAME],
  ["password", ContentType.PASSWORD],
  ["new-password", ContentType.NEW_PASSWORD],
  ["email", ContentType.EMAIL_ADDRESS],
  ["tel", ContentType.FULL_PHONE_NUMBER],
  ["name", ContentType.PERSON_FULL_NAME],
  ["given-name", ContentType.PERSON_FIRST_NAME],
  ["family-name", ContentType.PERSON_LAST_NAME],
  ["nickname", ContentType.NICKNAME],
  ["street-address", ContentType.FULL_STREET_ADDRESS],
  ["address-line2", ContentType.DETAIL_INFO_WITHOUT_STREET],
  ["city", ContentType.CITY_ADDRESS],
  ["region", ContentType.PROVINCE_ADDRESS],
  ["country", ContentType.COUNTRY_ADDRESS],
  ["credit-card", ContentType.BANK_CARD_NUMBER],
]);
// ArkUI reads a number without an alpha byte (`0x00RRGGBB`) as opaque, so a
// transparent color (`TimeField`'s and `OtpInput`'s hidden text) would show:
// a `#AARRGGBB` string keeps its alpha.
function argbColor(value: number): string {
  return "#" + (value >>> 0).toString(16).padStart(8, "0");
}

// The keyboards whose `InputType` keeps only digits of the field's text.
function digitsOnly(keyboard: string): boolean {
  return keyboard === "number" || keyboard === "number-password";
}

function inputType(value: string): InputType {
  const result = inputTypes.get(value);
  if (result === undefined) {
    throw new Error("Invalid editor keyboard");
  }
  return result;
}
function areaType(value: string): TextAreaType {
  const result = areaTypes.get(value);
  if (result === undefined) {
    throw new Error("Invalid multiline editor keyboard");
  }
  return result;
}
function enterType(value: string): EnterKeyType {
  const result = enterTypes.get(value);
  if (result === undefined) {
    throw new Error("Invalid editor return key");
  }
  return result;
}
function contentType(value?: string | null): ContentType | undefined {
  if (value == null) {
    return undefined;
  }
  const result = contentTypes.get(value);
  if (result === undefined) {
    throw new Error("Invalid editor autofill type");
  }
  return result;
}

const SINK_PAD_LEN: number = 64;
const SINK_PAD_MIN: number = 32;
const SINK_PAD: string = "\u200b".repeat(SINK_PAD_LEN);
const SINK_BYTE_LIMIT: number = 256;
const SINK_CONTEXT_BYTES: number = 128;

function isSinkSettings(s: EditorSettings): boolean {
  return !s.secure && s.reportPaste && s.hitTest === 3 && s.color === 0 && s.caretColor === 0;
}

function isImeCursorSinkSettings(s: EditorSettings): boolean {
  return !s.secure && s.reportPaste && s.hitTest === 3 && s.color === 0 && s.caretColor === 0;
}

function utf8CharBytes(code: number): number {
  return code <= 0x7f ? 1 : code <= 0x7ff ? 2 : code <= 0xffff ? 3 : 4;
}

function utf8ByteLength(text: string): number {
  let bytes = 0;
  for (const ch of Array.from(text)) {
    const code = ch.codePointAt(0) ?? 0;
    bytes += utf8CharBytes(code);
  }
  return bytes;
}

function utf8Tail(text: string, maxBytes: number): string {
  const chars = Array.from(text);
  let bytes = 0;
  let start = chars.length;
  while (start > 0) {
    const code = chars[start - 1].codePointAt(0) ?? 0;
    const b = utf8CharBytes(code);
    if (bytes + b > maxBytes) {
      break;
    }
    bytes += b;
    start -= 1;
  }
  return chars.slice(start).join("");
}

function leadingSinkPad(text: string): number {
  let pad = 0;
  while (pad < text.length && text.charCodeAt(pad) === 0x200b) {
    pad++;
  }
  return pad;
}

function isRegionalIndicator(cp: number): boolean {
  return cp >= 0x1f1e6 && cp <= 0x1f1ff;
}

function isTypedByCodePoint(cp: number): boolean {
  return (
    (cp >= 0x0590 && cp <= 0x08ff) ||
    (cp >= 0x0900 && cp <= 0x0dff) ||
    (cp >= 0x0e00 && cp <= 0x0eff) ||
    (cp >= 0x0f00 && cp <= 0x0fff) ||
    (cp >= 0x1000 && cp <= 0x109f) ||
    (cp >= 0x1780 && cp <= 0x17ff)
  );
}

function isHangulL(cp: number): boolean {
  return (cp >= 0x1100 && cp <= 0x115f) || (cp >= 0xa960 && cp <= 0xa97c);
}

function isHangulV(cp: number): boolean {
  return (
    (cp >= 0x1160 && cp <= 0x11a7) ||
    (cp >= 0xd7b0 && cp <= 0xd7c6) ||
    cp === 0x16d63 ||
    (cp >= 0x16d67 && cp <= 0x16d6a)
  );
}

function isHangulT(cp: number): boolean {
  return (cp >= 0x11a8 && cp <= 0x11ff) || (cp >= 0xd7cb && cp <= 0xd7fb);
}

// Exact UAX #29 Unicode 17.0.0 grapheme tables matching unicode-segmentation-1.13.3.
const INCB_LINKER_SET: Set<number> = new Set<number>([
  0x94d, 0x9cd, 0xacd, 0xb4d, 0xc4d, 0xd4d, 0x1039, 0x17d2, 0x1a60, 0x1b44, 0x1bab, 0xa9c0, 0xaaf6,
  0x10a3f, 0x11133, 0x113d0, 0x1193e, 0x11a47, 0x11a99, 0x11f42,
]);
const GC_CONTROL_RANGES: number[] = [
  0x0, 0x9, 0xb, 0xc, 0xe, 0x1f, 0x7f, 0x9f, 0xad, 0xad, 0x61c, 0x61c,
  0x180e, 0x180e, 0x200b, 0x200b, 0x200e, 0x200f, 0x2028, 0x202e, 0x2060, 0x206f, 0xfeff, 0xfeff,
  0xfff0, 0xfffb, 0x13430, 0x1343f, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0xe0000, 0xe001f, 0xe0080, 0xe00ff,
  0xe01f0, 0xe0fff,
];
const GC_PREPEND_RANGES: number[] = [
  0x600, 0x605, 0x6dd, 0x6dd, 0x70f, 0x70f, 0x890, 0x891, 0x8e2, 0x8e2, 0xd4e, 0xd4e,
  0x110bd, 0x110bd, 0x110cd, 0x110cd, 0x111c2, 0x111c3, 0x113d1, 0x113d1, 0x1193f, 0x1193f, 0x11941, 0x11941,
  0x11a84, 0x11a89, 0x11d46, 0x11d46, 0x11f02, 0x11f02,
];
const GC_INCB_CONSONANT_RANGES: number[] = [
  0x915, 0x939, 0x958, 0x95f, 0x978, 0x97f, 0x995, 0x9a8, 0x9aa, 0x9b0, 0x9b2, 0x9b2,
  0x9b6, 0x9b9, 0x9dc, 0x9dd, 0x9df, 0x9df, 0x9f0, 0x9f1, 0xa95, 0xaa8, 0xaaa, 0xab0,
  0xab2, 0xab3, 0xab5, 0xab9, 0xaf9, 0xaf9, 0xb15, 0xb28, 0xb2a, 0xb30, 0xb32, 0xb33,
  0xb35, 0xb39, 0xb5c, 0xb5d, 0xb5f, 0xb5f, 0xb71, 0xb71, 0xc15, 0xc28, 0xc2a, 0xc39,
  0xc58, 0xc5a, 0xd15, 0xd3a, 0x1000, 0x102a, 0x103f, 0x103f, 0x1050, 0x1055, 0x105a, 0x105d,
  0x1061, 0x1061, 0x1065, 0x1066, 0x106e, 0x1070, 0x1075, 0x1081, 0x108e, 0x108e, 0x1780, 0x17b3,
  0x1a20, 0x1a54, 0x1b0b, 0x1b0c, 0x1b13, 0x1b33, 0x1b45, 0x1b4c, 0x1b83, 0x1ba0, 0x1bae, 0x1baf,
  0x1bbb, 0x1bbd, 0xa989, 0xa98b, 0xa98f, 0xa9b2, 0xa9e0, 0xa9e4, 0xa9e7, 0xa9ef, 0xa9fa, 0xa9fe,
  0xaa60, 0xaa6f, 0xaa71, 0xaa73, 0xaa7a, 0xaa7a, 0xaa7e, 0xaa7f, 0xaae0, 0xaaea, 0xabc0, 0xabda,
  0x10a00, 0x10a00, 0x10a10, 0x10a13, 0x10a15, 0x10a17, 0x10a19, 0x10a35, 0x11103, 0x11126, 0x11144, 0x11144,
  0x11147, 0x11147, 0x11380, 0x11389, 0x1138b, 0x1138b, 0x1138e, 0x1138e, 0x11390, 0x113b5, 0x11900, 0x11906,
  0x11909, 0x11909, 0x1190c, 0x11913, 0x11915, 0x11916, 0x11918, 0x1192f, 0x11a00, 0x11a00, 0x11a0b, 0x11a32,
  0x11a50, 0x11a50, 0x11a5c, 0x11a83, 0x11f04, 0x11f10, 0x11f12, 0x11f33,
];
const GC_SPACING_MARK_RANGES: number[] = [
  0x903, 0x903, 0x93b, 0x93b, 0x93e, 0x940, 0x949, 0x94c, 0x94e, 0x94f, 0x982, 0x983,
  0x9bf, 0x9c0, 0x9c7, 0x9c8, 0x9cb, 0x9cc, 0xa03, 0xa03, 0xa3e, 0xa40, 0xa83, 0xa83,
  0xabe, 0xac0, 0xac9, 0xac9, 0xacb, 0xacc, 0xb02, 0xb03, 0xb40, 0xb40, 0xb47, 0xb48,
  0xb4b, 0xb4c, 0xbbf, 0xbbf, 0xbc1, 0xbc2, 0xbc6, 0xbc8, 0xbca, 0xbcc, 0xc01, 0xc03,
  0xc41, 0xc44, 0xc82, 0xc83, 0xcbe, 0xcbe, 0xcc1, 0xcc1, 0xcc3, 0xcc4, 0xcf3, 0xcf3,
  0xd02, 0xd03, 0xd3f, 0xd40, 0xd46, 0xd48, 0xd4a, 0xd4c, 0xd82, 0xd83, 0xdd0, 0xdd1,
  0xdd8, 0xdde, 0xdf2, 0xdf3, 0xe33, 0xe33, 0xeb3, 0xeb3, 0xf3e, 0xf3f, 0xf7f, 0xf7f,
  0x1031, 0x1031, 0x103b, 0x103c, 0x1056, 0x1057, 0x1084, 0x1084, 0x17b6, 0x17b6, 0x17be, 0x17c5,
  0x17c7, 0x17c8, 0x1923, 0x1926, 0x1929, 0x192b, 0x1930, 0x1931, 0x1933, 0x1938, 0x1a19, 0x1a1a,
  0x1a55, 0x1a55, 0x1a57, 0x1a57, 0x1a6d, 0x1a72, 0x1b04, 0x1b04, 0x1b3e, 0x1b41, 0x1b82, 0x1b82,
  0x1ba1, 0x1ba1, 0x1ba6, 0x1ba7, 0x1be7, 0x1be7, 0x1bea, 0x1bec, 0x1bee, 0x1bee, 0x1c24, 0x1c2b,
  0x1c34, 0x1c35, 0x1ce1, 0x1ce1, 0x1cf7, 0x1cf7, 0xa823, 0xa824, 0xa827, 0xa827, 0xa880, 0xa881,
  0xa8b4, 0xa8c3, 0xa952, 0xa952, 0xa983, 0xa983, 0xa9b4, 0xa9b5, 0xa9ba, 0xa9bb, 0xa9be, 0xa9bf,
  0xaa2f, 0xaa30, 0xaa33, 0xaa34, 0xaa4d, 0xaa4d, 0xaaeb, 0xaaeb, 0xaaee, 0xaaef, 0xaaf5, 0xaaf5,
  0xabe3, 0xabe4, 0xabe6, 0xabe7, 0xabe9, 0xabea, 0xabec, 0xabec, 0x11000, 0x11000, 0x11002, 0x11002,
  0x11082, 0x11082, 0x110b0, 0x110b2, 0x110b7, 0x110b8, 0x1112c, 0x1112c, 0x11145, 0x11146, 0x11182, 0x11182,
  0x111b3, 0x111b5, 0x111bf, 0x111bf, 0x111ce, 0x111ce, 0x1122c, 0x1122e, 0x11232, 0x11233, 0x112e0, 0x112e2,
  0x11302, 0x11303, 0x1133f, 0x1133f, 0x11341, 0x11344, 0x11347, 0x11348, 0x1134b, 0x1134c, 0x11362, 0x11363,
  0x113b9, 0x113ba, 0x113ca, 0x113ca, 0x113cc, 0x113cd, 0x11435, 0x11437, 0x11440, 0x11441, 0x11445, 0x11445,
  0x114b1, 0x114b2, 0x114b9, 0x114b9, 0x114bb, 0x114bc, 0x114be, 0x114be, 0x114c1, 0x114c1, 0x115b0, 0x115b1,
  0x115b8, 0x115bb, 0x115be, 0x115be, 0x11630, 0x11632, 0x1163b, 0x1163c, 0x1163e, 0x1163e, 0x116ac, 0x116ac,
  0x116ae, 0x116af, 0x1171e, 0x1171e, 0x11726, 0x11726, 0x1182c, 0x1182e, 0x11838, 0x11838, 0x11931, 0x11935,
  0x11937, 0x11938, 0x11940, 0x11940, 0x11942, 0x11942, 0x119d1, 0x119d3, 0x119dc, 0x119df, 0x119e4, 0x119e4,
  0x11a39, 0x11a39, 0x11a57, 0x11a58, 0x11a97, 0x11a97, 0x11b61, 0x11b61, 0x11b65, 0x11b65, 0x11b67, 0x11b67,
  0x11c2f, 0x11c2f, 0x11c3e, 0x11c3e, 0x11ca9, 0x11ca9, 0x11cb1, 0x11cb1, 0x11cb4, 0x11cb4, 0x11d8a, 0x11d8e,
  0x11d93, 0x11d94, 0x11d96, 0x11d96, 0x11ef5, 0x11ef6, 0x11f03, 0x11f03, 0x11f34, 0x11f35, 0x11f3e, 0x11f3f,
  0x1612a, 0x1612c, 0x16f51, 0x16f87,
];
const GC_EXTENDED_PICTOGRAPHIC_RANGES: number[] = [
  0xa9, 0xa9, 0xae, 0xae, 0x203c, 0x203c, 0x2049, 0x2049, 0x2122, 0x2122, 0x2139, 0x2139,
  0x2194, 0x2199, 0x21a9, 0x21aa, 0x231a, 0x231b, 0x2328, 0x2328, 0x23cf, 0x23cf, 0x23e9, 0x23f3,
  0x23f8, 0x23fa, 0x24c2, 0x24c2, 0x25aa, 0x25ab, 0x25b6, 0x25b6, 0x25c0, 0x25c0, 0x25fb, 0x25fe,
  0x2600, 0x2604, 0x260e, 0x260e, 0x2611, 0x2611, 0x2614, 0x2615, 0x2618, 0x2618, 0x261d, 0x261d,
  0x2620, 0x2620, 0x2622, 0x2623, 0x2626, 0x2626, 0x262a, 0x262a, 0x262e, 0x262f, 0x2638, 0x263a,
  0x2640, 0x2640, 0x2642, 0x2642, 0x2648, 0x2653, 0x265f, 0x2660, 0x2663, 0x2663, 0x2665, 0x2666,
  0x2668, 0x2668, 0x267b, 0x267b, 0x267e, 0x267f, 0x2692, 0x2697, 0x2699, 0x2699, 0x269b, 0x269c,
  0x26a0, 0x26a1, 0x26a7, 0x26a7, 0x26aa, 0x26ab, 0x26b0, 0x26b1, 0x26bd, 0x26be, 0x26c4, 0x26c5,
  0x26c8, 0x26c8, 0x26ce, 0x26cf, 0x26d1, 0x26d1, 0x26d3, 0x26d4, 0x26e9, 0x26ea, 0x26f0, 0x26f5,
  0x26f7, 0x26fa, 0x26fd, 0x26fd, 0x2702, 0x2702, 0x2705, 0x2705, 0x2708, 0x270d, 0x270f, 0x270f,
  0x2712, 0x2712, 0x2714, 0x2714, 0x2716, 0x2716, 0x271d, 0x271d, 0x2721, 0x2721, 0x2728, 0x2728,
  0x2733, 0x2734, 0x2744, 0x2744, 0x2747, 0x2747, 0x274c, 0x274c, 0x274e, 0x274e, 0x2753, 0x2755,
  0x2757, 0x2757, 0x2763, 0x2764, 0x2795, 0x2797, 0x27a1, 0x27a1, 0x27b0, 0x27b0, 0x27bf, 0x27bf,
  0x2934, 0x2935, 0x2b05, 0x2b07, 0x2b1b, 0x2b1c, 0x2b50, 0x2b50, 0x2b55, 0x2b55, 0x3030, 0x3030,
  0x303d, 0x303d, 0x3297, 0x3297, 0x3299, 0x3299, 0x1f004, 0x1f004, 0x1f02c, 0x1f02f, 0x1f094, 0x1f09f,
  0x1f0af, 0x1f0b0, 0x1f0c0, 0x1f0c0, 0x1f0cf, 0x1f0d0, 0x1f0f6, 0x1f0ff, 0x1f170, 0x1f171, 0x1f17e, 0x1f17f,
  0x1f18e, 0x1f18e, 0x1f191, 0x1f19a, 0x1f1ae, 0x1f1e5, 0x1f201, 0x1f20f, 0x1f21a, 0x1f21a, 0x1f22f, 0x1f22f,
  0x1f232, 0x1f23a, 0x1f23c, 0x1f23f, 0x1f249, 0x1f25f, 0x1f266, 0x1f321, 0x1f324, 0x1f393, 0x1f396, 0x1f397,
  0x1f399, 0x1f39b, 0x1f39e, 0x1f3f0, 0x1f3f3, 0x1f3f5, 0x1f3f7, 0x1f3fa, 0x1f400, 0x1f4fd, 0x1f4ff, 0x1f53d,
  0x1f549, 0x1f54e, 0x1f550, 0x1f567, 0x1f56f, 0x1f570, 0x1f573, 0x1f57a, 0x1f587, 0x1f587, 0x1f58a, 0x1f58d,
  0x1f590, 0x1f590, 0x1f595, 0x1f596, 0x1f5a4, 0x1f5a5, 0x1f5a8, 0x1f5a8, 0x1f5b1, 0x1f5b2, 0x1f5bc, 0x1f5bc,
  0x1f5c2, 0x1f5c4, 0x1f5d1, 0x1f5d3, 0x1f5dc, 0x1f5de, 0x1f5e1, 0x1f5e1, 0x1f5e3, 0x1f5e3, 0x1f5e8, 0x1f5e8,
  0x1f5ef, 0x1f5ef, 0x1f5f3, 0x1f5f3, 0x1f5fa, 0x1f64f, 0x1f680, 0x1f6c5, 0x1f6cb, 0x1f6d2, 0x1f6d5, 0x1f6e5,
  0x1f6e9, 0x1f6e9, 0x1f6eb, 0x1f6f0, 0x1f6f3, 0x1f6ff, 0x1f7da, 0x1f7ff, 0x1f80c, 0x1f80f, 0x1f848, 0x1f84f,
  0x1f85a, 0x1f85f, 0x1f888, 0x1f88f, 0x1f8ae, 0x1f8af, 0x1f8bc, 0x1f8bf, 0x1f8c2, 0x1f8cf, 0x1f8d9, 0x1f8ff,
  0x1f90c, 0x1f93a, 0x1f93c, 0x1f945, 0x1f947, 0x1f9ff, 0x1fa58, 0x1fa5f, 0x1fa6e, 0x1faff, 0x1fc00, 0x1fffd,
];
const INCB_EXTEND_RANGES: number[] = [
  0x300, 0x36f, 0x483, 0x489, 0x591, 0x5bd, 0x5bf, 0x5bf, 0x5c1, 0x5c2, 0x5c4, 0x5c5,
  0x5c7, 0x5c7, 0x610, 0x61a, 0x64b, 0x65f, 0x670, 0x670, 0x6d6, 0x6dc, 0x6df, 0x6e4,
  0x6e7, 0x6e8, 0x6ea, 0x6ed, 0x711, 0x711, 0x730, 0x74a, 0x7a6, 0x7b0, 0x7eb, 0x7f3,
  0x7fd, 0x7fd, 0x816, 0x819, 0x81b, 0x823, 0x825, 0x827, 0x829, 0x82d, 0x859, 0x85b,
  0x897, 0x89f, 0x8ca, 0x8e1, 0x8e3, 0x902, 0x93a, 0x93a, 0x93c, 0x93c, 0x941, 0x948,
  0x951, 0x957, 0x962, 0x963, 0x981, 0x981, 0x9bc, 0x9bc, 0x9be, 0x9be, 0x9c1, 0x9c4,
  0x9d7, 0x9d7, 0x9e2, 0x9e3, 0x9fe, 0x9fe, 0xa01, 0xa02, 0xa3c, 0xa3c, 0xa41, 0xa42,
  0xa47, 0xa48, 0xa4b, 0xa4d, 0xa51, 0xa51, 0xa70, 0xa71, 0xa75, 0xa75, 0xa81, 0xa82,
  0xabc, 0xabc, 0xac1, 0xac5, 0xac7, 0xac8, 0xae2, 0xae3, 0xafa, 0xaff, 0xb01, 0xb01,
  0xb3c, 0xb3c, 0xb3e, 0xb3f, 0xb41, 0xb44, 0xb55, 0xb57, 0xb62, 0xb63, 0xb82, 0xb82,
  0xbbe, 0xbbe, 0xbc0, 0xbc0, 0xbcd, 0xbcd, 0xbd7, 0xbd7, 0xc00, 0xc00, 0xc04, 0xc04,
  0xc3c, 0xc3c, 0xc3e, 0xc40, 0xc46, 0xc48, 0xc4a, 0xc4c, 0xc55, 0xc56, 0xc62, 0xc63,
  0xc81, 0xc81, 0xcbc, 0xcbc, 0xcbf, 0xcc0, 0xcc2, 0xcc2, 0xcc6, 0xcc8, 0xcca, 0xccd,
  0xcd5, 0xcd6, 0xce2, 0xce3, 0xd00, 0xd01, 0xd3b, 0xd3c, 0xd3e, 0xd3e, 0xd41, 0xd44,
  0xd57, 0xd57, 0xd62, 0xd63, 0xd81, 0xd81, 0xdca, 0xdca, 0xdcf, 0xdcf, 0xdd2, 0xdd4,
  0xdd6, 0xdd6, 0xddf, 0xddf, 0xe31, 0xe31, 0xe34, 0xe3a, 0xe47, 0xe4e, 0xeb1, 0xeb1,
  0xeb4, 0xebc, 0xec8, 0xece, 0xf18, 0xf19, 0xf35, 0xf35, 0xf37, 0xf37, 0xf39, 0xf39,
  0xf71, 0xf7e, 0xf80, 0xf84, 0xf86, 0xf87, 0xf8d, 0xf97, 0xf99, 0xfbc, 0xfc6, 0xfc6,
  0x102d, 0x1030, 0x1032, 0x1037, 0x103a, 0x103a, 0x103d, 0x103e, 0x1058, 0x1059, 0x105e, 0x1060,
  0x1071, 0x1074, 0x1082, 0x1082, 0x1085, 0x1086, 0x108d, 0x108d, 0x109d, 0x109d, 0x135d, 0x135f,
  0x1712, 0x1715, 0x1732, 0x1734, 0x1752, 0x1753, 0x1772, 0x1773, 0x17b4, 0x17b5, 0x17b7, 0x17bd,
  0x17c6, 0x17c6, 0x17c9, 0x17d1, 0x17d3, 0x17d3, 0x17dd, 0x17dd, 0x180b, 0x180d, 0x180f, 0x180f,
  0x1885, 0x1886, 0x18a9, 0x18a9, 0x1920, 0x1922, 0x1927, 0x1928, 0x1932, 0x1932, 0x1939, 0x193b,
  0x1a17, 0x1a18, 0x1a1b, 0x1a1b, 0x1a56, 0x1a56, 0x1a58, 0x1a5e, 0x1a62, 0x1a62, 0x1a65, 0x1a6c,
  0x1a73, 0x1a7c, 0x1a7f, 0x1a7f, 0x1ab0, 0x1add, 0x1ae0, 0x1aeb, 0x1b00, 0x1b03, 0x1b34, 0x1b3d,
  0x1b42, 0x1b43, 0x1b6b, 0x1b73, 0x1b80, 0x1b81, 0x1ba2, 0x1ba5, 0x1ba8, 0x1baa, 0x1bac, 0x1bad,
  0x1be6, 0x1be6, 0x1be8, 0x1be9, 0x1bed, 0x1bed, 0x1bef, 0x1bf3, 0x1c2c, 0x1c33, 0x1c36, 0x1c37,
  0x1cd0, 0x1cd2, 0x1cd4, 0x1ce0, 0x1ce2, 0x1ce8, 0x1ced, 0x1ced, 0x1cf4, 0x1cf4, 0x1cf8, 0x1cf9,
  0x1dc0, 0x1dff, 0x200d, 0x200d, 0x20d0, 0x20f0, 0x2cef, 0x2cf1, 0x2d7f, 0x2d7f, 0x2de0, 0x2dff,
  0x302a, 0x302f, 0x3099, 0x309a, 0xa66f, 0xa672, 0xa674, 0xa67d, 0xa69e, 0xa69f, 0xa6f0, 0xa6f1,
  0xa802, 0xa802, 0xa806, 0xa806, 0xa80b, 0xa80b, 0xa825, 0xa826, 0xa82c, 0xa82c, 0xa8c4, 0xa8c5,
  0xa8e0, 0xa8f1, 0xa8ff, 0xa8ff, 0xa926, 0xa92d, 0xa947, 0xa951, 0xa953, 0xa953, 0xa980, 0xa982,
  0xa9b3, 0xa9b3, 0xa9b6, 0xa9b9, 0xa9bc, 0xa9bd, 0xa9e5, 0xa9e5, 0xaa29, 0xaa2e, 0xaa31, 0xaa32,
  0xaa35, 0xaa36, 0xaa43, 0xaa43, 0xaa4c, 0xaa4c, 0xaa7c, 0xaa7c, 0xaab0, 0xaab0, 0xaab2, 0xaab4,
  0xaab7, 0xaab8, 0xaabe, 0xaabf, 0xaac1, 0xaac1, 0xaaec, 0xaaed, 0xabe5, 0xabe5, 0xabe8, 0xabe8,
  0xabed, 0xabed, 0xfb1e, 0xfb1e, 0xfe00, 0xfe0f, 0xfe20, 0xfe2f, 0xff9e, 0xff9f, 0x101fd, 0x101fd,
  0x102e0, 0x102e0, 0x10376, 0x1037a, 0x10a01, 0x10a03, 0x10a05, 0x10a06, 0x10a0c, 0x10a0f, 0x10a38, 0x10a3a,
  0x10ae5, 0x10ae6, 0x10d24, 0x10d27, 0x10d69, 0x10d6d, 0x10eab, 0x10eac, 0x10efa, 0x10eff, 0x10f46, 0x10f50,
  0x10f82, 0x10f85, 0x11001, 0x11001, 0x11038, 0x11046, 0x11070, 0x11070, 0x11073, 0x11074, 0x1107f, 0x11081,
  0x110b3, 0x110b6, 0x110b9, 0x110ba, 0x110c2, 0x110c2, 0x11100, 0x11102, 0x11127, 0x1112b, 0x1112d, 0x11132,
  0x11134, 0x11134, 0x11173, 0x11173, 0x11180, 0x11181, 0x111b6, 0x111be, 0x111c0, 0x111c0, 0x111c9, 0x111cc,
  0x111cf, 0x111cf, 0x1122f, 0x11231, 0x11234, 0x11237, 0x1123e, 0x1123e, 0x11241, 0x11241, 0x112df, 0x112df,
  0x112e3, 0x112ea, 0x11300, 0x11301, 0x1133b, 0x1133c, 0x1133e, 0x1133e, 0x11340, 0x11340, 0x1134d, 0x1134d,
  0x11357, 0x11357, 0x11366, 0x1136c, 0x11370, 0x11374, 0x113b8, 0x113b8, 0x113bb, 0x113c0, 0x113c2, 0x113c2,
  0x113c5, 0x113c5, 0x113c7, 0x113c9, 0x113ce, 0x113cf, 0x113d2, 0x113d2, 0x113e1, 0x113e2, 0x11438, 0x1143f,
  0x11442, 0x11444, 0x11446, 0x11446, 0x1145e, 0x1145e, 0x114b0, 0x114b0, 0x114b3, 0x114b8, 0x114ba, 0x114ba,
  0x114bd, 0x114bd, 0x114bf, 0x114c0, 0x114c2, 0x114c3, 0x115af, 0x115af, 0x115b2, 0x115b5, 0x115bc, 0x115bd,
  0x115bf, 0x115c0, 0x115dc, 0x115dd, 0x11633, 0x1163a, 0x1163d, 0x1163d, 0x1163f, 0x11640, 0x116ab, 0x116ab,
  0x116ad, 0x116ad, 0x116b0, 0x116b7, 0x1171d, 0x1171d, 0x1171f, 0x1171f, 0x11722, 0x11725, 0x11727, 0x1172b,
  0x1182f, 0x11837, 0x11839, 0x1183a, 0x11930, 0x11930, 0x1193b, 0x1193d, 0x11943, 0x11943, 0x119d4, 0x119d7,
  0x119da, 0x119db, 0x119e0, 0x119e0, 0x11a01, 0x11a0a, 0x11a33, 0x11a38, 0x11a3b, 0x11a3e, 0x11a51, 0x11a56,
  0x11a59, 0x11a5b, 0x11a8a, 0x11a96, 0x11a98, 0x11a98, 0x11b60, 0x11b60, 0x11b62, 0x11b64, 0x11b66, 0x11b66,
  0x11c30, 0x11c36, 0x11c38, 0x11c3d, 0x11c3f, 0x11c3f, 0x11c92, 0x11ca7, 0x11caa, 0x11cb0, 0x11cb2, 0x11cb3,
  0x11cb5, 0x11cb6, 0x11d31, 0x11d36, 0x11d3a, 0x11d3a, 0x11d3c, 0x11d3d, 0x11d3f, 0x11d45, 0x11d47, 0x11d47,
  0x11d90, 0x11d91, 0x11d95, 0x11d95, 0x11d97, 0x11d97, 0x11ef3, 0x11ef4, 0x11f00, 0x11f01, 0x11f36, 0x11f3a,
  0x11f40, 0x11f41, 0x11f5a, 0x11f5a, 0x13440, 0x13440, 0x13447, 0x13455, 0x1611e, 0x16129, 0x1612d, 0x1612f,
  0x16af0, 0x16af4, 0x16b30, 0x16b36, 0x16f4f, 0x16f4f, 0x16f8f, 0x16f92, 0x16fe4, 0x16fe4, 0x16ff0, 0x16ff1,
  0x1bc9d, 0x1bc9e, 0x1cf00, 0x1cf2d, 0x1cf30, 0x1cf46, 0x1d165, 0x1d169, 0x1d16d, 0x1d172, 0x1d17b, 0x1d182,
  0x1d185, 0x1d18b, 0x1d1aa, 0x1d1ad, 0x1d242, 0x1d244, 0x1da00, 0x1da36, 0x1da3b, 0x1da6c, 0x1da75, 0x1da75,
  0x1da84, 0x1da84, 0x1da9b, 0x1da9f, 0x1daa1, 0x1daaf, 0x1e000, 0x1e006, 0x1e008, 0x1e018, 0x1e01b, 0x1e021,
  0x1e023, 0x1e024, 0x1e026, 0x1e02a, 0x1e08f, 0x1e08f, 0x1e130, 0x1e136, 0x1e2ae, 0x1e2ae, 0x1e2ec, 0x1e2ef,
  0x1e4ec, 0x1e4ef, 0x1e5ee, 0x1e5ef, 0x1e6e3, 0x1e6e3, 0x1e6e6, 0x1e6e6, 0x1e6ee, 0x1e6ef, 0x1e6f5, 0x1e6f5,
  0x1e8d0, 0x1e8d6, 0x1e944, 0x1e94a, 0x1f3fb, 0x1f3ff, 0xe0020, 0xe007f, 0xe0100, 0xe01ef,
];

const GC_ANY = 0;
const GC_CR = 1;
const GC_LF = 2;
const GC_CONTROL = 3;
const GC_EXTEND = 4;
const GC_ZWJ = 5;
const GC_SPACING_MARK = 6;
const GC_PREPEND = 7;
const GC_INCB_CONSONANT = 8;
const GC_EXTENDED_PICTOGRAPHIC = 9;
const GC_REGIONAL_INDICATOR = 10;
const GC_L = 11;
const GC_V = 12;
const GC_T = 13;
const GC_LV = 14;
const GC_LVT = 15;

function inCodePointRanges(cp: number, ranges: number[]): boolean {
  let lo = 0;
  let hi = (ranges.length >> 1) - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const base = mid << 1;
    const start = ranges[base];
    const end = ranges[base + 1];
    if (cp < start) {
      hi = mid - 1;
    } else if (cp > end) {
      lo = mid + 1;
    } else {
      return true;
    }
  }
  return false;
}

function graphemeCategory(cp: number): number {
  if (cp <= 0x7e) {
    if (cp >= 0x20) {
      return GC_ANY;
    }
    if (cp === 0x0a) {
      return GC_LF;
    }
    if (cp === 0x0d) {
      return GC_CR;
    }
    return GC_CONTROL;
  }
  if (cp === 0x200d) {
    return GC_ZWJ;
  }
  if (cp === 0x200c || INCB_LINKER_SET.has(cp) || inCodePointRanges(cp, INCB_EXTEND_RANGES)) {
    return GC_EXTEND;
  }
  if (cp >= 0xac00 && cp <= 0xd7a3) {
    return (cp - 0xac00) % 28 === 0 ? GC_LV : GC_LVT;
  }
  if (isRegionalIndicator(cp)) {
    return GC_REGIONAL_INDICATOR;
  }
  if (isHangulL(cp)) {
    return GC_L;
  }
  if (isHangulV(cp)) {
    return GC_V;
  }
  if (isHangulT(cp)) {
    return GC_T;
  }
  if (inCodePointRanges(cp, GC_CONTROL_RANGES)) {
    return GC_CONTROL;
  }
  if (inCodePointRanges(cp, GC_PREPEND_RANGES)) {
    return GC_PREPEND;
  }
  if (inCodePointRanges(cp, GC_SPACING_MARK_RANGES)) {
    return GC_SPACING_MARK;
  }
  if (inCodePointRanges(cp, GC_INCB_CONSONANT_RANGES)) {
    return GC_INCB_CONSONANT;
  }
  if (inCodePointRanges(cp, GC_EXTENDED_PICTOGRAPHIC_RANGES)) {
    return GC_EXTENDED_PICTOGRAPHIC;
  }
  return GC_ANY;
}

function splitSinkUnits(text: string, richEditorByCodePoint: boolean): string[] {
  const scalars = Array.from(text);
  const units: string[] = [];
  if (scalars.length === 0) {
    return units;
  }
  let start = 0;
  let firstCp = scalars[0].codePointAt(0) ?? 0;
  let prevCat = graphemeCategory(firstCp);
  let risOdd = prevCat === GC_REGIONAL_INDICATOR;
  let emojiState = prevCat === GC_EXTENDED_PICTOGRAPHIC ? 1 : 0;
  let incbState = prevCat === GC_INCB_CONSONANT ? 1 : 0;

  const pushCluster = (end: number): void => {
    if (richEditorByCodePoint && isTypedByCodePoint(firstCp) && end - start > 1) {
      for (let j = start; j < end; j++) {
        units.push(scalars[j]);
      }
    } else {
      units.push(scalars.slice(start, end).join(""));
    }
  };

  for (let i = 1; i < scalars.length; i++) {
    const cp = scalars[i].codePointAt(0) ?? 0;
    const cat = graphemeCategory(cp);
    let isBreak = true;
    if (prevCat === GC_CR && cat === GC_LF) {
      isBreak = false; // GB3
    } else if (
      prevCat === GC_CONTROL ||
      prevCat === GC_CR ||
      prevCat === GC_LF ||
      cat === GC_CONTROL ||
      cat === GC_CR ||
      cat === GC_LF
    ) {
      isBreak = true; // GB4, GB5
    } else if (
      prevCat === GC_L &&
      (cat === GC_L || cat === GC_V || cat === GC_LV || cat === GC_LVT)
    ) {
      isBreak = false; // GB6
    } else if ((prevCat === GC_LV || prevCat === GC_V) && (cat === GC_V || cat === GC_T)) {
      isBreak = false; // GB7
    } else if ((prevCat === GC_LVT || prevCat === GC_T) && cat === GC_T) {
      isBreak = false; // GB8
    } else if (cat === GC_EXTEND || cat === GC_ZWJ || cat === GC_SPACING_MARK) {
      isBreak = false; // GB9, GB9a
    } else if (prevCat === GC_PREPEND) {
      isBreak = false; // GB9b
    } else if (cat === GC_INCB_CONSONANT && incbState === 2) {
      isBreak = false; // GB9c
    } else if (prevCat === GC_ZWJ && cat === GC_EXTENDED_PICTOGRAPHIC && emojiState === 2) {
      isBreak = false; // GB11
    } else if (prevCat === GC_REGIONAL_INDICATOR && cat === GC_REGIONAL_INDICATOR && risOdd) {
      isBreak = false; // GB12, GB13
    }

    if (isBreak) {
      pushCluster(i);
      start = i;
      firstCp = cp;
      risOdd = cat === GC_REGIONAL_INDICATOR;
      emojiState = cat === GC_EXTENDED_PICTOGRAPHIC ? 1 : 0;
      incbState = cat === GC_INCB_CONSONANT ? 1 : 0;
    } else {
      if (cat === GC_REGIONAL_INDICATOR) {
        risOdd = !risOdd;
      } else {
        risOdd = false;
      }
      if (cat === GC_EXTENDED_PICTOGRAPHIC) {
        emojiState = 1;
      } else if (cat === GC_EXTEND) {
        emojiState = emojiState === 1 ? 1 : 0;
      } else if (cat === GC_ZWJ) {
        emojiState = emojiState === 1 ? 2 : 0;
      } else {
        emojiState = 0;
      }
      if (cat === GC_INCB_CONSONANT) {
        incbState = 1;
      } else if (INCB_LINKER_SET.has(cp)) {
        incbState = incbState >= 1 ? 2 : 0;
      } else if (inCodePointRanges(cp, INCB_EXTEND_RANGES)) {
        // Keep incbState unchanged across InCB_Extend scalars (including ZWJ).
      } else {
        incbState = 0;
      }
    }
    prevCat = cat;
  }
  pushCluster(scalars.length);
  return units;
}

interface MobileRichChunkInfo {
  k: number;
  fullUnits: string[];
  cutIndex: number;
  bisected: boolean;
}

class EditorEvent implements EditorEventPayload {
  readonly kind: string;
  readonly text: string;
  readonly count: number;
  readonly start: number;
  readonly end: number;
  readonly width: number;
  readonly height: number;
  readonly x: number;
  readonly y: number;
  readonly html?: string | null;
  readonly files?: string | null;
  readonly pastedFiles?: string | null;
  readonly image?: string | null;
  readonly imageTooLarge?: number | null;
  constructor(
    entry: EditorEntry,
    kind: string,
    text: string,
    start = 0,
    end = 0,
    width = 0,
    height = 0,
    x = 0,
    y = 0,
    html?: string | null,
    files?: string | null,
    image?: string | null,
    imageTooLarge?: number | null,
    pastedFiles?: string | null,
  ) {
    this.kind = kind;
    this.text = text;
    this.count = entry.count;
    this.start = start;
    this.end = end;
    this.width = width;
    this.height = height;
    this.x = x;
    this.y = y;
    this.html = html;
    this.files = files;
    this.pastedFiles = pastedFiles;
    this.image = image;
    this.imageTooLarge = imageTooLarge;
  }
}

class EditorModifier implements AttributeModifier<TextInputAttribute | TextAreaAttribute> {
  private entry: EditorEntry;
  constructor(entry: EditorEntry) {
    this.entry = entry;
  }
  applyNormalAttribute(node: TextInputAttribute | TextAreaAttribute): void {
    const s = this.entry.settings;
    // `nsh-core` already scales `fontSize` by `font_scale` (honoring `allowFontScaling`
    // and `maxFontSizeMultiplier`), so pass `vp` rather than ArkUI's default `fp` to
    // avoid double-scaling when `fontSizeScale: "followSystem"` is active.
    const fontSize = `${s.fontSize}vp`;
    const fontStyle = s.italic ? FontStyle.Italic : FontStyle.Normal;
    const placeholderFont: Font = {
      size: fontSize,
      weight: s.fontWeight,
      style: fontStyle,
    };
    if (s.fontFamily) {
      placeholderFont.family = s.fontFamily;
    }
    node
      .width(s.width)
      .height(this.entry.editorHeight())
      .padding(0)
      .borderWidth(0)
      // The outer NSH node owns corners; theme rounding would clip this content box.
      .borderRadius(0)
      .backgroundColor(Color.Transparent)
      .fontSize(fontSize)
      .fontWeight(s.fontWeight)
      .fontStyle(fontStyle)
      .fontColor(argbColor(s.color))
      .placeholderFont(placeholderFont)
      .placeholderColor(argbColor(s.placeholderColor))
      .caretColor(argbColor(s.caretColor))
      .selectedBackgroundColor(argbColor(s.selectionColor))
      .enabled(s.accessibility?.disabled !== true)
      .enableKeyboardOnFocus(s.editable)
      .enablePreviewText(s.editable)
      .barState(BarState.Off)
      .accessibilityText(s.accessibility?.label ?? "")
      .accessibilityDescription(
        s.accessibility?.api23 === true &&
          deviceInfo.sdkApiVersion >= 23 &&
          typeof (node as EditorStateAttribute).accessibilityStateDescription === "function"
          ? s.accessibility?.hint ?? ""
          : [s.accessibility?.hint ?? "", s.accessibility?.stateDescription ?? ""]
              .filter((part: string): boolean => part.length > 0)
              .join(", "),
      )
      .accessibilityLevel(
        s.accessibility?.hidden === true
          ? "no-hide-descendants"
          : s.accessibility?.accessible === false
            ? "no"
            : "yes",
      )
      .textAlign(s.align as TextAlign)
      .direction(s.rtl ? Direction.Rtl : Direction.Ltr)
      .autoCapitalizationMode(s.capitalize as AutoCapitalizationMode)
      .enterKeyType(enterType(s.enterKey))
      // Enforce maxLength via Rust Unicode-scalar + grapheme-boundary logic
      // (`willChange` / `insertText`) instead of ArkUI's UTF-16 code-unit limit.
      .maxLength(2147483647)
      .enableAutoFill(s.autoFill)
      .contentType(contentType(s.contentType))
      .hitTestBehavior(s.hitTest as HitTestMode);
    if (
      s.accessibility?.api23 === true &&
      deviceInfo.sdkApiVersion >= 23 &&
      typeof (node as EditorStateAttribute).accessibilityStateDescription === "function"
    ) {
      (node as EditorStateAttribute).accessibilityStateDescription(
        s.accessibility?.stateDescription ?? "",
      );
    }
    if (s.fontFamily) {
      node.fontFamily(s.fontFamily);
    }
    node.fontFeature(s.fontFeature ?? "");
    node.letterSpacing(`${s.letterSpacing ?? 0}vp`);
    if (s.multiline && !s.secure) {
      (node as TextAreaAttribute).type(areaType(s.keyboard));
    } else {
      (node as TextInputAttribute)
        .type(inputType(s.keyboard))
        .showPasswordIcon(false)
        .showUnderline(false);
    }
  }
}

class EditorSystemMenu implements EditMenuOptions {
  private readonly entry: EditorEntry;
  constructor(entry: EditorEntry) {
    this.entry = entry;
  }
  onCreateMenu(menuItems: Array<TextMenuItem>): Array<TextMenuItem> {
    return menuItems.filter(
      (item: TextMenuItem): boolean =>
        item.id.equals(TextMenuItemId.CUT) ||
        item.id.equals(TextMenuItemId.COPY) ||
        item.id.equals(TextMenuItemId.PASTE) ||
        item.id.equals(TextMenuItemId.SELECT_ALL),
    );
  }
  onMenuItemClick(_menuItem: TextMenuItem, _range: TextRange): boolean {
    // The system performs Cut, Copy, Paste and Select All natively; the
    // native input reports the result through onChange/onPaste.
    return false;
  }
}

interface EditorContentParams {
  entry: EditorEntry;
}

@Builder
function editorContent(params: EditorContentParams) {
  if (params.entry.settings.multiline && !params.entry.settings.secure) {
    Scroll(params.entry.scroller) {
      TextArea({
        text: params.entry.displayText(),
        placeholder: params.entry.settings.placeholder,
        controller: params.entry.area,
      })
        .id(`nsh-editor-${params.entry.settings.targetId}`)
        .attributeModifier(new EditorModifier(params.entry))
        .editMenuOptions(new EditorSystemMenu(params.entry))
        .onChange((text: string, preview?: PreviewText) => params.entry.change(text, preview))
        .onFocus(() => params.entry.emit("focus"))
        .onBlur(() => params.entry.emit("blur"))
        .onSubmit((_key: EnterKeyType, event?: SubmitEvent) => params.entry.submit(event))
        .onTextSelectionChange((start: number, end: number) => params.entry.selection(start, end))
        .onContentScroll(() => params.entry.scrolled())
        .onPaste((text: string, event: PasteEvent) => params.entry.paste(text, event))
        .onWillChange((info: EditableTextChangeValue): boolean => params.entry.willChange(info))
        .onWillInsert((value: InsertValue): boolean => params.entry.willInsert(value))
        .onWillDelete((info: DeleteValue): boolean => {
          if (!params.entry.canEdit()) return false;
          const key =
            info.direction === TextDeleteDirection.FORWARD ? "Delete" : "Backspace";
          if (!params.entry.isSink() || params.entry.text.length === 0 || key === "Delete") {
            params.entry.editKey(key);
          }
          return true;
        })
        .onMouse((event: MouseEvent): void => params.entry.handleMouse(event))
        .onTouch((event: TouchEvent): void => params.entry.handleTouch(event))
        .onAppear(() => params.entry.appeared())
    }
    .width(params.entry.settings.width)
    .height(params.entry.settings.height)
    .scrollable(ScrollDirection.Vertical)
    .scrollBar(params.entry.settings.scrollbarVisible ? BarState.Auto : BarState.Off)
    .clip(true)
    .hitTestBehavior(params.entry.settings.hitTest as HitTestMode)
    .onKeyEventDispatch((event: KeyEvent): boolean => params.entry.dispatchKeyEvent(event))
    .onDidScroll(() => params.entry.scrolled());
  } else {
    Stack() {
      TextInput({
        text: params.entry.displayText(),
        placeholder: params.entry.settings.placeholder,
        controller: params.entry.line,
      })
        .id(`nsh-editor-${params.entry.settings.targetId}`)
        .attributeModifier(new EditorModifier(params.entry))
        .editMenuOptions(new EditorSystemMenu(params.entry))
        .onChange((text: string, preview?: PreviewText) => params.entry.change(text, preview))
        .onFocus(() => params.entry.emit("focus"))
        .onBlur(() => params.entry.emit("blur"))
        .onSubmit((_key: EnterKeyType, event: SubmitEvent) => params.entry.submit(event))
        .onTextSelectionChange((start: number, end: number) => params.entry.selection(start, end))
        .onContentScroll(() => params.entry.scrolled())
        .onPaste((text: string, event: PasteEvent) => params.entry.paste(text, event))
        .onWillChange((info: EditableTextChangeValue): boolean => params.entry.willChange(info))
        .onWillInsert((value: InsertValue): boolean => params.entry.willInsert(value))
        .onWillDelete((info: DeleteValue): boolean => {
          if (!params.entry.canEdit()) return false;
          const key =
            info.direction === TextDeleteDirection.FORWARD ? "Delete" : "Backspace";
          if (!params.entry.isSink() || params.entry.text.length === 0 || key === "Delete") {
            params.entry.editKey(key);
          }
          return true;
        })
        .onMouse((event: MouseEvent): void => params.entry.handleMouse(event))
        .onTouch((event: TouchEvent): void => params.entry.handleTouch(event))
        .onAppear(() => params.entry.appeared());
    }
    .width(params.entry.settings.width)
    .height(params.entry.settings.height)
    .hitTestBehavior(params.entry.settings.hitTest as HitTestMode)
    .onKeyEventDispatch((event: KeyEvent): boolean => params.entry.dispatchKeyEvent(event));
  }
}

// Failed retirement cannot release a BuilderNode still borrowed by native code.
const quarantinedEditors: Set<EditorEntry> = new Set();
// Track the active editor per NshRuntimeContext so separate windows/surfaces never blur each other.
const activeEditorsByContext: Map<NshRuntimeContext, EditorEntry> = new Map();

export function syncActiveEditorImeCursor(): void {
  for (const entry of activeEditorsByContext.values()) {
    entry.refreshImeCursor();
  }
}

interface EditMenuParams {
  entry: EditorEntry;
  x: number;
  y: number;
  width: number;
  height: number;
  actions: string[];
}

function modifierPressed(event: KeyEvent, key: string): boolean {
  try {
    return event.getModifierKeyState ? event.getModifierKeyState([key]) : false;
  } catch {
    return false;
  }
}

// The system's own text selection menu labels, so every language the platform
// supports is covered and the wording matches the menu a native text view shows.
function editActionLabel(action: string): ResourceStr {
  switch (action) {
    case "cut":
      return $r("sys.string.general_cut");
    case "copy":
      return $r("sys.string.general_copy");
    case "paste":
      return $r("sys.string.general_paste");
    case "selectAll":
      return $r("sys.string.general_select_all");
    default:
      return action;
  }
}

@Component
struct EditMenuView {
  entry!: EditorEntry;
  @Prop x: number = 0;
  @Prop y: number = 0;
  @Prop selWidth: number = 0;
  @Prop selHeight: number = 0;
  @Prop actions: string[] = [];
  @State private menuW: number = 0;
  @State private menuH: number = 36;
  @State private overlayOriginX: number = 0;
  @State private overlayOriginY: number = 0;

  private posX(): number {
    const centerX = this.x + this.selWidth * 0.5;
    if (this.menuW <= 0) {
      return Math.max(8, centerX - 80 - this.overlayOriginX);
    }
    let winW = 360;
    try {
      let cur = this.entry.node.getFrameNode();
      while (cur?.getParent()) {
        cur = cur.getParent();
      }
      const size = cur?.getMeasuredSize();
      if (size && size.width > 0) {
        winW = this.getUIContext().px2vp(size.width);
      }
    } catch {}
    const left = Math.max(8, Math.min(winW - this.menuW - 8, centerX - this.menuW * 0.5));
    return left - this.overlayOriginX;
  }

  private posY(): number {
    const above = this.y - this.menuH - 10;
    const targetY = above >= 48 ? above : this.y + Math.max(this.selHeight, 20) + 26;
    return targetY - this.overlayOriginY;
  }

  build() {
    WithTheme({ colorMode: this.entry.colorMode() }) {
      Row() {
        ForEach(
          this.actions,
          (action: string, index: number) => {
            if (index > 0) {
              Divider()
                .vertical(true)
                .height(16)
                .color($r("sys.color.comp_divider"))
                .strokeWidth("1px");
            }
            if (action === "paste") {
              EditMenuPasteControl({
                onPaste: (): void => {
                  this.entry.chooseEditAction("paste");
                },
              });
            } else {
              Row() {
                Text(editActionLabel(action))
                  .fontSize($r("sys.float.Body_M"))
                  .fontWeight(FontWeight.Medium)
                  .fontColor($r("sys.color.font_primary"));
              }
              .height(36)
              .padding({
                left: $r("sys.float.padding_level6"),
                right: $r("sys.float.padding_level6"),
              })
              .alignItems(VerticalAlign.Center)
              .focusable(false)
              .onClick((): void => {
                this.entry.chooseEditAction(action);
              });
            }
          },
          (action: string): string => action,
        )
      }
      .height(36)
      .alignItems(VerticalAlign.Center)
      .backgroundColor($r("sys.color.comp_background_primary"))
      .borderRadius(18)
      .border({
        width: "1px",
        color: $r("sys.color.comp_divider"),
      })
      .shadow(ShadowStyle.OUTER_DEFAULT_MD)
      .focusable(false)
      .onTouch((event: TouchEvent): void => {
        if (event.type === TouchType.Down) {
          this.entry.markMenuInteraction();
        } else if (event.type === TouchType.Cancel) {
          this.entry.clearMenuInteraction();
        } else if (event.type === TouchType.Up) {
          this.entry.scheduleClearMenuInteraction();
        }
      })
      .onAreaChange((_old: Area, area: Area): void => {
        const w = Number(area.width);
        const h = Number(area.height);
        const gx = Number(area.globalPosition.x);
        const gy = Number(area.globalPosition.y);
        const lx = Number(area.position.x);
        const ly = Number(area.position.y);
        if (w > 0) {
          this.menuW = w;
        }
        if (h > 0) {
          this.menuH = h;
        }
        if (Number.isFinite(gx) && Number.isFinite(lx)) {
          this.overlayOriginX = gx - lx;
        }
        if (Number.isFinite(gy) && Number.isFinite(ly)) {
          this.overlayOriginY = gy - ly;
        }
      })
      .position({ x: this.posX(), y: this.posY() })
    };
  }
}

@Builder
function editMenuBuilder(params: EditMenuParams) {
  EditMenuView({
    entry: params.entry,
    x: params.x,
    y: params.y,
    selWidth: params.width,
    selHeight: params.height,
    actions: params.actions,
  });
}

class EditorSizeCallback extends FrameCallback {
  private entry: EditorEntry;
  constructor(entry: EditorEntry) {
    super();
    this.entry = entry;
  }
  onIdle(_timeLeft: number): void {
    this.entry.measureSize();
  }
}
class EditorSelectAllCallback extends FrameCallback {
  private entry: EditorEntry;
  private gen: number;
  constructor(entry: EditorEntry, gen: number) {
    super();
    this.entry = entry;
    this.gen = gen;
  }
  onIdle(_timeLeft: number): void {
    this.entry.applySelectAllOnFocus(this.gen);
  }
}
class EditorEntry {
  readonly node: BuilderNode<[EditorContentParams]>;
  readonly scroller: Scroller = new Scroller();
  readonly line: TextInputController = new TextInputController();
  readonly area: TextAreaController = new TextAreaController();
  settings: EditorSettings;
  text: string;
  count: number;
  private updating: boolean = false;
  private closed: boolean = false;
  private retired: boolean = false;
  private disposed: boolean = false;
  private sdkBusy: boolean = false;
  private attached: boolean = false;
  private appearedPending: boolean = false;
  private disposePending: boolean = false;
  private focusedOnce: boolean = false;
  private focusRequested: boolean = false;
  private context: NshRuntimeContext;
  private sizePending: boolean = false;
  private contentWidth: number = -1;
  private contentHeight: number = -1;
  private focused: boolean = false;
  private preview: string = "";
  private previewStart: number = 0;
  private testComposing: boolean = false;
  private revealCaret: boolean = false;
  private caretIndex: number = -1;
  private caretX: number = 0;
  private caretY: number = 0;
  private caretHeight: number = 0;
  private selStart: number = 0;
  private selEnd: number = 0;
  private pendingScroll?: EditorCommand;
  private editMenuContent?: ComponentContent<EditMenuParams>;
  private editMenuUi?: UIContext;
  private menuInteracting: boolean = false;
  private menuInteractTimer: number = -1;
  private undoStack: string[] = [];
  private redoStack: string[] = [];
  private imeCursorKey: string = "";
  private consumedPasteKey: boolean = false;
  private rustText: string = "";
  private committedRustText: string = "";
  private terminalSentText: string = "";
  private mobileParaPrefix: string = "";
  private awaitingMobileRichRefill: boolean = false;
  private rustEmptied: string = "";
  private padLen: number = 0;
  private undoWipedSnapshot: string = "";
  private sinkSelStart?: number = undefined;
  private sinkSelEnd?: number = undefined;
  private focusGen: number = 0;
  private userContextVersion: number = 0;
  private applyingPaste: boolean = false;
  private pasteQueue: Promise<void> = Promise.resolve();
  private nextPasteToken: number = 0;
  private pointerFocusing: boolean = false;
  private pointerActive: boolean = false;
  private pointerMoved: boolean = false;
  private pointerSuppressSelect: boolean = false;
  private pointerDownX: number = 0;
  private pointerDownY: number = 0;
  private pressActive: boolean = false;
  private pressMoved: boolean = false;
  private pressDownX: number = 0;
  private pressDownY: number = 0;
  private lastClickTime: number = 0;
  private lastClickX: number = 0;
  private lastClickY: number = 0;
  private pendingSelectAllGen: number = 0;
  private explicitSelectionAfterFocusGen: number = 0;
  private pendingSelection?: [number, number];
  private pendingSelectionVersion: number = 0;
  constructor(settings: EditorSettings, context: NshRuntimeContext) {
    this.context = context;
    this.settings = settings;
    this.rustText = settings.text;
    this.committedRustText = settings.text;
    this.terminalSentText = settings.text;
    if (isSinkSettings(settings)) {
      this.text = SINK_PAD + settings.text;
      this.padLen = SINK_PAD_LEN;
    } else {
      this.text = settings.text;
      this.padLen = 0;
    }
    this.count = settings.count;
    this.selStart = this.text.length;
    this.selEnd = this.text.length;
    this.node = new BuilderNode<[EditorContentParams]>(this.editorUIContext());
  }
  isSink(): boolean {
    return isSinkSettings(this.settings);
  }
  private isDesktopSink(): boolean {
    return (
      this.settings.desktop === true ||
      (this.settings.desktop === undefined && (this.context.isDesktop?.() ?? false))
    );
  }
  private sinkPadLen(): number {
    return Math.min(this.padLen, leadingSinkPad(this.text));
  }
  isImeCursorSink(): boolean {
    return isImeCursorSinkSettings(this.settings);
  }
  private editorUIContext(): UIContext {
    if (this.settings.windowId != null && this.context.getWindowUIContext) {
      const subUi = this.context.getWindowUIContext(this.settings.windowId);
      if (subUi !== undefined) {
        return subUi;
      }
    }
    const id = `nsh-editor-${this.settings.targetId}`;
    return this.context.getUIContextFor ? this.context.getUIContextFor(id) : this.context.getUIContext();
  }
  refreshImeCursor(): void {
    if (this.closed || !this.focused || !this.isImeCursorSink() || !this.context.isActive()) {
      return;
    }
    this.imeCursorKey = "";
    this.scheduleSize();
  }
  private pinSinkCaret(): void {
    const end = this.text.length;
    this.selStart = end;
    this.selEnd = end;
    try {
      if (this.settings.multiline && !this.settings.secure) {
        this.area.setTextSelection(end, end);
      } else {
        this.line.setTextSelection(end, end);
      }
    } catch {}
  }
  create(): void {
    this.updating = true;
    this.sdkBusy = true;
    try {
      this.node.build(wrapBuilder(editorContent), { entry: this });
      if (this.closed || !this.context.isActive()) {
        throw new Error("Editor creation was cancelled");
      }
      const accepted = this.context.attachNativeNode(
        this.settings.targetId,
        this.node.getFrameNode(),
      );
      if (!accepted || this.closed) {
        throw new Error("Native editor target is no longer live");
      }
      this.attached = true;
    } catch (error) {
      this.dispose();
      throw new Error(String(error));
    } finally {
      this.updating = false;
      this.sdkBusy = false;
      if (this.disposePending) {
        this.disposePending = false;
        this.release();
      }
      this.autoFocus();
    }
  }
  update(settings: EditorSettings): void {
    if (this.closed) {
      throw new Error("Native editor is retired");
    }
    if (
      settings.targetId !== this.settings.targetId ||
      settings.multiline !== this.settings.multiline
    ) {
      throw new Error("Editor replacement requires a new generation");
    }
    const sink = isSinkSettings(settings);
    if (sink ? settings.count >= this.count : settings.count === this.count) {
      if (sink) {
        // While composition is active, Rust defers controlled text updates from the
        // engine; same-count layout/style updates carry uncommitted UI-thread state.text
        // and must not promote committedRustText or clobber active sink tracking.
        if (this.preview.length > 0 || this.testComposing) {
          this.settings = settings;
          this.refresh();
          return;
        }
        const countAdvanced = settings.count > this.count;
        if (countAdvanced) {
          this.count = settings.count;
        }
        this.sinkSelStart = undefined;
        this.sinkSelEnd = undefined;
        this.awaitingMobileRichRefill = false;
        if (countAdvanced || settings.text.length === 0 || settings.text !== this.rustText) {
          this.mobileParaPrefix = "";
        }
        if (settings.text.length > 0 && settings.text !== this.rustText) {
          this.undoWipedSnapshot = "";
        }
        if (settings.text.length === 0) {
          if (this.rustText.length > 0) {
            this.rustEmptied = this.rustText;
            this.rustText = "";
            this.committedRustText = "";
            this.terminalSentText = "";
          }
          if (this.sinkPadLen() < SINK_PAD_MIN || this.text.length < SINK_PAD_MIN) {
            this.text = SINK_PAD;
            this.padLen = SINK_PAD_LEN;
          }
        } else {
          this.rustText = settings.text;
          this.committedRustText = settings.text;
          this.terminalSentText = settings.text;
          this.rustEmptied = "";
          this.text = SINK_PAD + settings.text;
          this.padLen = SINK_PAD_LEN;
        }
      } else {
        this.undoWipedSnapshot = "";
        const prevLen = this.text.length;
        if (this.text !== settings.text) {
          this.userContextVersion += 1;
          this.pendingSelection = undefined;
        }
        this.text = settings.text;
        this.padLen = 0;
        if (this.selStart >= prevLen && this.selEnd >= prevLen) {
          this.selStart = this.text.length;
          this.selEnd = this.text.length;
        } else {
          this.selStart = Math.min(this.selStart, this.text.length);
          this.selEnd = Math.min(Math.max(this.selStart, this.selEnd), this.text.length);
        }
      }
    } else {
      this.undoWipedSnapshot = "";
    }
    this.settings = settings;
    if (this.isSink() && this.preview.length === 0 && this.text.length === 0) {
      this.text = SINK_PAD;
      this.padLen = SINK_PAD_LEN;
    }
    this.refresh();
  }
  displayText(): string {
    if (this.testComposing && this.preview.length > 0 && !this.isSink()) {
      const at = Math.max(0, Math.min(this.text.length, this.previewStart));
      return this.text.slice(0, at) + this.preview + this.text.slice(at);
    }
    return this.text;
  }
  private refresh(): void {
    this.updating = true;
    this.sdkBusy = true;
    try {
      this.node.update({ entry: this });
      if (this.isSink() && this.focused && this.preview.length === 0) {
        this.pinSinkCaret();
      }
    } finally {
      this.updating = false;
      this.sdkBusy = false;
      if (this.disposePending) {
        this.disposePending = false;
        this.release();
      }
      this.autoFocus();
    }
    this.scheduleSize();
  }
  // Both soft and hardware editing use these SDK callbacks. The native key
  // event path handles shortcuts/KeyDown independently and never emits KeyPress.
  editKey(key: string): void {
    for (const character of key === "Backspace" || key === "Enter" ? [key] : Array.from(key)) {
      this.emit("key", character === "\n" ? "Enter" : character);
    }
  }
  canEdit(): boolean {
    return (
      this.updating || (this.settings.editable && this.settings.accessibility?.disabled !== true)
    );
  }
  private planEdit(
    start: number,
    end: number,
    inserted: string,
    normalizePaste: boolean,
  ): EditorPlannedEdit {
    if (this.context.editorPlanEdit) {
      try {
        return this.context.editorPlanEdit(
          this.settings.targetId,
          this.text,
          start,
          end,
          inserted,
          normalizePaste,
        );
      } catch {}
    }
    const clampedStart = Math.max(0, Math.min(this.text.length, start));
    const clampedEnd = Math.max(clampedStart, Math.min(this.text.length, end));
    let normalized = inserted;
    if (normalizePaste) {
      normalized = normalized.replace(/\r\n?/g, "\n");
      if (!(this.settings.multiline && !this.settings.secure)) {
        normalized = normalized.replace(/\n/g, " ");
      }
    }
    if (digitsOnly(this.settings.keyboard)) {
      normalized = normalized.replace(/\D/g, "");
    }
    const prefix = this.text.slice(0, clampedStart);
    const suffix = this.text.slice(clampedEnd);
    const maxLen = this.settings.maxLength;
    let clipped = normalized;
    if (maxLen != null) {
      const existing = Array.from(prefix).length + Array.from(suffix).length;
      const room = Math.max(0, maxLen - existing);
      clipped = Array.from(normalized).slice(0, room).join("");
    }
    const next = prefix + clipped + suffix;
    const caret = clampedStart + clipped.length;
    return { text: next, clipped, caret, changed: next !== this.text };
  }
  private planReplace(previous: string, candidate: string): EditorPlannedEdit {
    if (this.context.editorPlanReplace) {
      try {
        return this.context.editorPlanReplace(this.settings.targetId, previous, candidate);
      } catch {}
    }
    const maxLen = this.settings.maxLength;
    if (maxLen == null || Array.from(candidate).length <= maxLen) {
      return {
        text: candidate,
        clipped: candidate,
        caret: candidate.length,
        changed: candidate !== previous,
      };
    }
    const trimmed = Array.from(candidate).slice(0, maxLen).join("");
    return {
      text: trimmed,
      clipped: trimmed,
      caret: trimmed.length,
      changed: trimmed !== previous,
    };
  }
  willChange(info: EditableTextChangeValue): boolean {
    if (!this.canEdit()) {
      return false;
    }
    if (this.updating || this.isSink()) {
      return true;
    }
    // Preserve IME pre-edit composition; enforce maxLength once committed.
    if (info.previewText && info.previewText.value.length > 0) {
      return true;
    }
    if (this.settings.maxLength == null) {
      return true;
    }
    const previous = this.text;
    const planned = this.planReplace(previous, info.content);
    if (planned.text === info.content) {
      return true;
    }
    if (planned.changed) {
      const expectedVersion = this.userContextVersion;
      const expectedFocusGen = this.focusGen;
      Promise.resolve().then((): void => {
        if (
          this.closed ||
          !this.context.isActive() ||
          this.text !== previous ||
          this.userContextVersion !== expectedVersion ||
          this.focusGen !== expectedFocusGen
        ) {
          return;
        }
        this.pushUndoState(this.text);
        this.applyProgrammaticText(planned.text, planned.caret);
      });
    }
    return false;
  }
  willInsert(value: InsertValue): boolean {
    if (!this.canEdit()) {
      return false;
    }
    if (this.isSink()) {
      this.undoWipedSnapshot = "";
      return true;
    }
    if (this.preview.length === 0 && this.settings.maxLength != null) {
      const start =
        this.selEnd > this.selStart
          ? Math.min(this.text.length, this.selStart)
          : Math.max(0, Math.min(this.text.length, value.insertOffset));
      const end =
        this.selEnd > this.selStart ? Math.min(this.text.length, this.selEnd) : start;
      const planned = this.planEdit(start, end, value.insertValue, false);
      if (planned.clipped.length === 0) {
        return true;
      }
    }
    this.editKey(value.insertValue);
    return true;
  }
  handleMouse(event: MouseEvent): void {
    if (this.isSink()) {
      return;
    }
    if (event.action === MouseAction.Press) {
      if (event.button !== MouseButton.Left) {
        return;
      }
      if (this.settings.accessibility?.disabled !== true) {
        this.pressActive = true;
        this.pressMoved = false;
        this.pressDownX = event.x;
        this.pressDownY = event.y;
      }
      const now = Date.now();
      const dx = event.x - this.lastClickX;
      const dy = event.y - this.lastClickY;
      const isDoubleClick = now - this.lastClickTime <= 500 && dx * dx + dy * dy <= 144;
      this.lastClickTime = now;
      this.lastClickX = event.x;
      this.lastClickY = event.y;
      let shift = false;
      try {
        shift = event.getModifierKeyState ? event.getModifierKeyState(["Shift"]) : false;
      } catch {}
      if (!this.focused && this.settings.selectTextOnFocus) {
        this.pointerFocusing = true;
        this.pointerActive = true;
        this.pointerMoved = false;
        this.pointerSuppressSelect = shift || isDoubleClick;
        this.pointerDownX = event.x;
        this.pointerDownY = event.y;
      }
    } else if (event.action === MouseAction.Move) {
      if (this.pressActive && !this.pressMoved) {
        const dx = event.x - this.pressDownX;
        const dy = event.y - this.pressDownY;
        if (dx * dx + dy * dy > 64) {
          this.pressMoved = true;
        }
      }
      if (this.pointerActive && !this.pointerMoved) {
        const dx = event.x - this.pointerDownX;
        const dy = event.y - this.pointerDownY;
        if (dx * dx + dy * dy > 16) {
          this.pointerMoved = true;
          this.pointerSuppressSelect = true;
          this.pendingSelectAllGen = 0;
        }
      }
    } else if (event.action === MouseAction.Release) {
      if (event.button !== MouseButton.Left) {
        return;
      }
      const shouldPress = this.pressActive && !this.pressMoved;
      this.pressActive = false;
      this.pressMoved = false;
      if (this.pointerActive) {
        this.pointerActive = false;
        const shouldSelect =
          this.pointerFocusing && !this.pointerSuppressSelect && !this.pointerMoved;
        this.pointerFocusing = false;
        if (
          shouldSelect &&
          this.focused &&
          this.pendingSelectAllGen === this.focusGen &&
          this.explicitSelectionAfterFocusGen !== this.focusGen
        ) {
          this.scheduleSelectAllOnFocus(this.focusGen);
        } else {
          this.pendingSelectAllGen = 0;
        }
      }
      const maxW = this.settings.width;
      const maxH = this.editorHeight();
      if (
        shouldPress &&
        this.settings.accessibility?.disabled !== true &&
        event.x >= 0 &&
        event.y >= 0 &&
        (maxW <= 0 || event.x <= maxW) &&
        (maxH <= 0 || event.y <= maxH)
      ) {
        this.emit("press", "", 0, 0, 0, 0, event.x, event.y);
      }
    }
  }
  handleTouch(event: TouchEvent): void {
    // Mouse clicks already go through `handleMouse` (with Shift & button info).
    if (event.source === SourceType.Mouse || this.isSink()) {
      return;
    }
    const touch = event.touches.length > 0 ? event.touches[0] : undefined;
    if (event.type === TouchType.Down) {
      if (touch && event.touches.length === 1) {
        if (this.settings.accessibility?.disabled !== true) {
          this.pressActive = true;
          this.pressMoved = false;
          this.pressDownX = touch.x;
          this.pressDownY = touch.y;
        }
        const now = Date.now();
        const dx = touch.x - this.lastClickX;
        const dy = touch.y - this.lastClickY;
        const isDoubleTap = now - this.lastClickTime <= 500 && dx * dx + dy * dy <= 576;
        this.lastClickTime = now;
        this.lastClickX = touch.x;
        this.lastClickY = touch.y;
        if (!this.focused && this.settings.selectTextOnFocus) {
          this.pointerFocusing = true;
          this.pointerActive = true;
          this.pointerMoved = false;
          this.pointerSuppressSelect = isDoubleTap;
          this.pointerDownX = touch.x;
          this.pointerDownY = touch.y;
        }
      } else {
        this.pressActive = false;
        this.pressMoved = false;
      }
    } else if (event.type === TouchType.Move) {
      if (this.pressActive && !this.pressMoved && touch) {
        const dx = touch.x - this.pressDownX;
        const dy = touch.y - this.pressDownY;
        if (dx * dx + dy * dy > 64) {
          this.pressMoved = true;
        }
      }
      if (this.pointerActive && !this.pointerMoved && touch) {
        const dx = touch.x - this.pointerDownX;
        const dy = touch.y - this.pointerDownY;
        if (dx * dx + dy * dy > 64) {
          this.pointerMoved = true;
          this.pointerSuppressSelect = true;
          this.pendingSelectAllGen = 0;
        }
      }
    } else if (event.type === TouchType.Up) {
      const shouldPress = this.pressActive && !this.pressMoved;
      this.pressActive = false;
      this.pressMoved = false;
      if (this.pointerActive) {
        this.pointerActive = false;
        const shouldSelect =
          this.pointerFocusing && !this.pointerSuppressSelect && !this.pointerMoved;
        this.pointerFocusing = false;
        if (
          shouldSelect &&
          this.focused &&
          this.pendingSelectAllGen === this.focusGen &&
          this.explicitSelectionAfterFocusGen !== this.focusGen
        ) {
          this.scheduleSelectAllOnFocus(this.focusGen);
        } else {
          this.pendingSelectAllGen = 0;
        }
      }
      const maxW = this.settings.width;
      const maxH = this.editorHeight();
      if (
        shouldPress &&
        touch &&
        this.settings.accessibility?.disabled !== true &&
        touch.x >= 0 &&
        touch.y >= 0 &&
        (maxW <= 0 || touch.x <= maxW) &&
        (maxH <= 0 || touch.y <= maxH)
      ) {
        this.emit("press", "", 0, 0, 0, 0, touch.x, touch.y);
      }
    } else if (event.type === TouchType.Cancel) {
      this.pressActive = false;
      this.pressMoved = false;
      this.pointerActive = false;
      this.pointerFocusing = false;
      this.pointerMoved = false;
      this.pointerSuppressSelect = false;
      this.pendingSelectAllGen = 0;
    }
  }
  private scheduleSelectAllOnFocus(gen: number): void {
    if (this.closed || !this.context.isActive()) {
      return;
    }
    try {
      this.editorUIContext().postFrameCallback(new EditorSelectAllCallback(this, gen));
    } catch {
      setTimeout((): void => {
        this.applySelectAllOnFocus(gen);
      }, 0);
    }
  }
  applySelectAllOnFocus(gen: number): void {
    if (
      this.closed ||
      !this.context.isActive() ||
      !this.focused ||
      this.focusGen !== gen ||
      !this.settings.selectTextOnFocus ||
      this.isSink() ||
      this.pointerActive ||
      this.pointerSuppressSelect ||
      this.explicitSelectionAfterFocusGen === gen ||
      this.text.length === 0
    ) {
      return;
    }
    const end = this.text.length;
    this.selStart = 0;
    this.selEnd = end;
    this.pendingSelection = undefined;
    this.applyEditorSelection(0, end);
    this.selection(0, end);
  }
  private applyEditorSelection(start: number, end: number): void {
    this.updating = true;
    try {
      if (this.settings.multiline && !this.settings.secure) {
        this.area.setTextSelection(start, end);
      } else {
        this.line.setTextSelection(start, end);
      }
    } catch {
    } finally {
      this.updating = false;
    }
  }
  colorMode(): ThemeColorMode {
    return this.context.colorMode ? this.context.colorMode() : ThemeColorMode.SYSTEM;
  }
  dispatchKeyEvent(event: KeyEvent): boolean {
    const wasConsumedPasteUp =
      event.type === KeyType.Up &&
      event.keyCode === KeyCode.KEYCODE_V &&
      this.consumedPasteKey;
    if (wasConsumedPasteUp) {
      this.consumedPasteKey = false;
    }
    if (this.keyEvent(event)) {
      return true;
    }
    if (wasConsumedPasteUp) {
      return true;
    }
    if (this.canEdit() && this.focused && this.preview.length === 0) {
      if (
        event.type === KeyType.Down &&
        event.keyCode === KeyCode.KEYCODE_V &&
        modifierPressed(event, "Ctrl") &&
        !modifierPressed(event, "Alt") &&
        !modifierPressed(event, "Shift") &&
        event.metaKey !== 1
      ) {
        this.consumedPasteKey = true;
        this.pasteFromShortcut();
        return true;
      }
    }
    try {
      return this.editorUIContext().dispatchKeyEvent(`nsh-editor-${this.settings.targetId}`, event);
    } catch {
      return false;
    }
  }
  private resetMobileRichForPaste(): void {
    const richEditorSink =
      this.settings.multiline &&
      !this.settings.scrollbarVisible &&
      this.settings.editActions === true;
    if (richEditorSink && !this.isDesktopSink()) {
      if (this.preview.length > 0) {
        this.commitComposition();
      }
      this.awaitingMobileRichRefill = true;
      this.mobileParaPrefix = "";
      this.rustText = "";
      this.committedRustText = "";
      this.rustEmptied = "";
      if (this.preview.length === 0) {
        this.text = SINK_PAD;
        this.padLen = SINK_PAD_LEN;
        this.refresh();
      }
    }
  }
  private finishPaste(
    text: string,
    html?: string | null,
    files?: string | null,
    image?: string | null,
    tooLarge?: number | null,
    pastedFiles?: string | null,
    pasteToken: number = 0,
  ): void {
    this.applyingPaste = true;
    try {
      this.emit(
        "paste",
        text,
        pasteToken,
        0,
        0,
        0,
        0,
        0,
        html,
        files,
        image,
        tooLarge,
        pastedFiles,
      );
      if (!this.settings.reportPaste && this.canEdit() && text.length > 0) {
        this.insertText(text, true);
      }
    } finally {
      this.applyingPaste = false;
    }
  }
  private enqueuePaste(
    dataPromise: Promise<ExtractedPasteData | undefined>,
    fallbackPlain: string | undefined,
    fallbackEditAction: boolean,
  ): void {
    const expectedFocusGen = this.focusGen;
    const expectedUserVersion = this.userContextVersion;
    const isSink = this.isSink();
    let pasteToken = 0;
    if (isSink) {
      this.nextPasteToken = (this.nextPasteToken % 0x7fffffff) + 1;
      pasteToken = this.nextPasteToken;
      this.resetMobileRichForPaste();
      this.emit("paste-wait", "", pasteToken);
    }
    const stillValid = (): boolean =>
      !this.closed &&
      this.context.isActive() &&
      (isSink ||
        (this.focused &&
          this.focusGen === expectedFocusGen &&
          this.userContextVersion === expectedUserVersion));
    this.pasteQueue = this.pasteQueue
      .then(async (): Promise<void> => {
        let rich: ExtractedPasteData | undefined = undefined;
        try {
          rich = await dataPromise;
        } catch {
          rich = undefined;
        }
        let settled = false;
        try {
          if (!stillValid()) {
            closePastedFilesFds(rich?.pastedFiles);
            if (isSink) {
              this.emit("paste-cancel", "", pasteToken);
              settled = true;
            }
            return;
          }
          if (!rich) {
            if (fallbackPlain !== undefined) {
              this.finishPaste(
                fallbackPlain,
                undefined,
                undefined,
                undefined,
                undefined,
                undefined,
                isSink ? pasteToken : 0,
              );
              settled = true;
            } else if (fallbackEditAction) {
              this.emit("edit-action", "paste", isSink ? pasteToken : 0);
              settled = true;
            } else if (isSink) {
              this.emit("paste-cancel", "", pasteToken);
              settled = true;
            }
            return;
          }
          const hasRichNonText =
            rich.files !== undefined ||
            rich.pastedFiles !== undefined ||
            rich.image !== undefined ||
            rich.tooLarge !== undefined;
          const pastedText =
            rich.text.length > 0 ? rich.text : hasRichNonText ? "" : (fallbackPlain ?? "");
          this.finishPaste(
            pastedText,
            rich.html,
            rich.files,
            rich.image,
            rich.tooLarge,
            rich.pastedFiles,
            isSink ? pasteToken : 0,
          );
          settled = true;
        } finally {
          if (isSink && !settled && !this.closed && this.context.isActive()) {
            this.emit("paste-cancel", "", pasteToken);
          }
        }
      })
      .catch((): void => {});
  }
  private pasteFromShortcut(): void {
    if (!hasClipboardData()) {
      return;
    }
    // Consume HarmonyOS pasteboard_service's one-shot Ctrl+V read grant
    // directly before TextArea's built-in handler reads plain text only.
    const dataPromise = startClipboardRead(this.settings.pasteMaxSize ?? undefined);
    if (dataPromise !== undefined) {
      this.enqueuePaste(dataPromise, undefined, true);
    } else {
      if (this.isSink()) {
        this.resetMobileRichForPaste();
      }
      this.emit("edit-action", "paste");
    }
  }
  keyEvent(event: KeyEvent): boolean {
    if (!this.attached || this.closed || !this.context.isActive() || !this.context.editorKeyEvent) {
      return false;
    }
    const action = event.type === KeyType.Down ? 1 : event.type === KeyType.Up ? 2 : 0;
    if (action === 0) {
      return false;
    }
    const lockState = event as KeyEventLockState;
    const capsLock =
      typeof lockState.isCapsLockOn === "boolean" ? lockState.isCapsLockOn : undefined;
    const consumed = this.context.editorKeyEvent(this.settings.targetId, {
      action,
      keyCode: event.keyCode,
      keyText: event.keyText ?? "",
      unicode: event.unicode ?? 0,
      ctrl: modifierPressed(event, "Ctrl"),
      alt: modifierPressed(event, "Alt"),
      shift: modifierPressed(event, "Shift"),
      cmd: event.metaKey === 1,
      capsLock,
      timestamp: event.timestamp ?? 0,
    });
    if (consumed) {
      event.stopPropagation();
      return true;
    }
    return false;
  }
  editorHeight(): number {
    return this.settings.multiline && !this.settings.secure && !this.isSink()
      ? Math.max(this.settings.height, this.contentHeight)
      : this.settings.height;
  }
  paste(text: string, event: PasteEvent): void {
    event.preventDefault?.();
    // Synchronous fast path when no Paste listener is attached and default
    // paste mode only needs the plain text ArkUI already supplied.
    if (!this.settings.reportPaste && !this.settings.listensPaste && !this.isSink()) {
      if (this.canEdit() && text.length > 0) {
        this.insertText(text, true);
      }
      return;
    }
    const dataPromise = startClipboardRead(this.settings.pasteMaxSize ?? undefined);
    if (dataPromise !== undefined) {
      this.enqueuePaste(dataPromise, text, false);
      return;
    }
    if (this.isSink()) {
      this.resetMobileRichForPaste();
    }
    this.finishPaste(text);
  }
  selection(start: number, end: number): void {
    if (this.isSink()) {
      if (
        this.focused &&
        !this.updating &&
        this.preview.length === 0 &&
        (start !== this.text.length || end !== this.text.length)
      ) {
        this.pinSinkCaret();
      }
      return;
    }
    const clampedStart = Math.max(0, start);
    const clampedEnd = Math.max(clampedStart, end);
    if (this.pointerActive) {
      this.pendingSelection = undefined;
    } else if (
      this.pendingSelection !== undefined &&
      this.pendingSelectionVersion === this.userContextVersion
    ) {
      if (
        clampedStart !== this.pendingSelection[0] ||
        clampedEnd !== this.pendingSelection[1]
      ) {
        return;
      }
      this.pendingSelection = undefined;
    }
    const changed = clampedStart !== this.selStart || clampedEnd !== this.selEnd;
    if (this.pointerActive && clampedEnd > clampedStart) {
      this.pointerSuppressSelect = true;
      this.pendingSelectAllGen = 0;
    }
    this.selStart = clampedStart;
    this.selEnd = clampedEnd;
    if (changed && !this.applyingPaste) {
      this.userContextVersion += 1;
    }
    this.emit("selection", "", start, end);
    this.imeCursorKey = "";
    this.revealCaret = true;
    this.scheduleSize();
  }
  scrolled(): void {
    if (this.settings.multiline && !this.settings.secure) {
      const offset = this.scroller.currentOffset();
      this.emit(
        "scroll",
        "",
        0,
        0,
        Math.max(this.settings.width, this.contentWidth),
        Math.max(this.settings.height, this.contentHeight),
        offset.xOffset,
        offset.yOffset,
      );
    }
    this.scheduleSize();
  }
  change(text: string, preview?: PreviewText): void {
    if (this.updating || this.closed || !this.canEdit()) {
      return;
    }
    const composed = preview?.value ?? "";
    const display = this.displayText();
    if (
      this.testComposing &&
      composed.length === 0 &&
      (text === display ||
        (digitsOnly(this.settings.keyboard) && text === display.replace(/\D/g, "")))
    ) {
      return;
    }
    this.testComposing = false;
    const start = Math.max(0, preview?.offset ?? 0);
    const wasComposing = this.preview.length > 0;
    const previewChanged =
      composed.length > 0 && (composed !== this.preview || start !== this.previewStart);
    this.preview = composed;
    this.previewStart = start;
    if (this.isSink()) {
      this.sinkChange(text, composed, start, wasComposing, previewChanged);
      return;
    }
    // Mark composition before ChangeText can cause a controlled update.
    if (previewChanged) {
      this.emit("composition", composed, start, start + composed.length);
    }
    let next = text;
    if (digitsOnly(this.settings.keyboard)) {
      // ArkUI's number input keeps only digits even of the text the app
      // sets (`09:00` shows as `0900`), and reports that as a change; the
      // other platforms filter only what is typed. The app's text with
      // its separators dropped is that rewrite, not an edit.
      const shown = this.text.replace(/\D/g, "");
      if (text === shown) {
        if (wasComposing && composed.length === 0) {
          this.emit("composition", "", start, start);
        }
        return;
      }
      // An edit of the digits shown, as an edit of the app's text: the app's
      // text up to the last digit both still agree on (all of it when every
      // digit is kept), then what the user typed after it.
      let common = 0;
      while (common < shown.length && common < text.length && shown[common] === text[common]) {
        common++;
      }
      let at = 0;
      if (common === shown.length) {
        at = this.text.length;
      } else {
        for (let i = 0, seen = 0; seen < common && i < this.text.length; i++) {
          if (/\d/.test(this.text[i]) && ++seen === common) {
            at = i + 1;
          }
        }
      }
      next = this.text.slice(0, at) + text.slice(common);
    }
    if (this.text !== next) {
      this.pushUndoState(this.text);
      this.text = next;
      this.userContextVersion += 1;
      this.pendingSelection = undefined;
      this.emit("change", next);
    }
    if (wasComposing && composed.length === 0) {
      this.emit("composition", "", start, start);
    }
    this.imeCursorKey = "";
    this.revealCaret = true;
    this.scheduleSize();
  }
  private sinkChange(
    text: string,
    composed: string,
    start: number,
    wasComposing: boolean,
    previewChanged: boolean,
  ): void {
    this.sinkSelStart = undefined;
    this.sinkSelEnd = undefined;
    const terminalSink = !this.settings.multiline;
    const richEditorSink =
      this.settings.multiline && !this.settings.scrollbarVisible && this.settings.editActions === true;
    const mobileRich = richEditorSink && !this.isDesktopSink();
    const prevFullText = this.text;
    const prevPad = this.sinkPadLen();
    const prevUser = prevFullText.slice(prevPad);
    const rawLeadPad = leadingSinkPad(text);
    const isDeleteToDocStart = prevFullText !== text && rawLeadPad === 0 && prevPad >= SINK_PAD_MIN;
    const isSystemUndo =
      this.undoWipedSnapshot.length >= SINK_PAD_MIN &&
      prevFullText !== text &&
      !isDeleteToDocStart &&
      text === prevFullText + this.undoWipedSnapshot;
    const nextPad = isDeleteToDocStart
      ? 0
      : isSystemUndo
        ? prevPad
        : Math.min(prevPad, rawLeadPad);
    const sinkStart = Math.max(0, start - nextPad);
    // Align with nsh-base's `sink.emptied.take_if(|old| old.encode_utf16().count() != start)`:
    // if composition starts at a different caret offset than rustEmptied, drop rustEmptied.
    if (
      !wasComposing &&
      composed.length > 0 &&
      this.rustText.length === 0 &&
      this.rustEmptied.length > 0 &&
      this.rustEmptied.length !== sinkStart
    ) {
      this.rustEmptied = "";
    }
    if (prevFullText !== text) {
      this.text = text;
      this.padLen = nextPad;
      let prevCompositionEnded = !wasComposing;
      const endCompositionIfFinished = (): void => {
        if (!prevCompositionEnded && composed.length === 0) {
          prevCompositionEnded = true;
          this.emit("composition", "", sinkStart, sinkStart);
        }
      };
      const forceBreakComposition = (): void => {
        if (!prevCompositionEnded) {
          prevCompositionEnded = true;
          this.emit("composition", "", sinkStart, sinkStart);
        }
      };
      let emittedNextComposition = false;
      if (isDeleteToDocStart) {
        if (terminalSink && wasComposing && this.terminalSentText.length > 0) {
          this.commitTerminalSink("", true, forceBreakComposition);
        } else if (this.rustText.length > 0 || (terminalSink && this.terminalSentText.length > 0)) {
          this.emit("change", "");
          this.rustText = "";
          this.committedRustText = "";
          this.terminalSentText = "";
          this.rustEmptied = "";
        }
        this.mobileParaPrefix = "";
        if (text.length === 0) {
          this.awaitingMobileRichRefill = false;
        }
        this.undoWipedSnapshot = text.length === 0 ? prevFullText : "";
        forceBreakComposition();
        this.emit("delete-to-doc-start");
        if (text.length > 0) {
          this.applySinkDiff(0, text, undefined, undefined, false);
        }
      } else if (isSystemUndo) {
        this.mobileParaPrefix = "";
        if (mobileRich) {
          this.awaitingMobileRichRefill = true;
        }
        this.undoWipedSnapshot = "";
        forceBreakComposition();
        this.emit("undo");
        if (composed.length === 0) {
          this.text = SINK_PAD;
          this.padLen = SINK_PAD_LEN;
          this.refresh();
          return;
        }
      } else {
        this.undoWipedSnapshot = "";
        const padDeleted = prevPad - nextPad;
        const nextUser = text.slice(nextPad);
        let prevUserDeleted = 0;
        let inserted = "";
        const mobileChunk = mobileRich
          ? this.measureMobileRichChunk(this.mobileParaPrefix, this.rustText)
          : undefined;
        const isPureAppend =
          padDeleted === 0 && nextUser.length >= prevUser.length && nextUser.startsWith(prevUser);
        if (isPureAppend) {
          // Pure append onto prevUser never deletes any preceding cluster (even if
          // a combining mark joins across a bisected prefix boundary).
          prevUserDeleted = 0;
          inserted = nextUser.slice(prevUser.length);
        } else {
          const prevUserUnits = splitSinkUnits(prevUser, richEditorSink);
          const nextUserUnits = splitSinkUnits(nextUser, richEditorSink);
          let userPrefix = 0;
          const limit = Math.min(prevUserUnits.length, nextUserUnits.length);
          while (userPrefix < limit && prevUserUnits[userPrefix] === nextUserUnits[userPrefix]) {
            userPrefix++;
          }
          if (
            mobileRich &&
            padDeleted === 0 &&
            userPrefix === 0 &&
            prevUserUnits.length > 0 &&
            nextUserUnits.length > 0 &&
            nextUserUnits[0].length > prevUserUnits[0].length &&
            nextUserUnits[0].startsWith(prevUserUnits[0])
          ) {
            prevUserDeleted = prevUserUnits.length - 1;
            inserted =
              nextUserUnits[0].slice(prevUserUnits[0].length) + nextUserUnits.slice(1).join("");
          } else {
            prevUserDeleted = prevUserUnits.length - userPrefix;
            inserted = nextUserUnits.slice(userPrefix).join("");
          }
          if (mobileRich) {
            const fullKnownPara = this.mobileParaPrefix + this.rustText;
            if (fullKnownPara.length > prevUser.length && fullKnownPara.endsWith(prevUser)) {
              // Suffix-aware context-prefixed diff: even when a prior bisected
              // replacement expanded rustText with refilled prefix chars while
              // <TextArea> kept prevUser, effectivePrefix supplies the full
              // paragraph prefix so UAX #29 clusters are never mis-paired.
              const effectivePrefix = fullKnownPara.slice(0, fullKnownPara.length - prevUser.length);
              const prevChunk = this.measureMobileRichChunk(effectivePrefix, prevUser);
              if (padDeleted > 0) {
                prevUserDeleted = prevChunk.k;
                inserted = nextUser;
              } else {
                const fullPrevUnits = prevChunk.fullUnits;
                const fullNext = effectivePrefix + nextUser;
                const fullNextUnits = splitSinkUnits(fullNext, true);
                let fp = 0;
                const flimit = Math.min(fullPrevUnits.length, fullNextUnits.length);
                while (fp < flimit && fullPrevUnits[fp] === fullNextUnits[fp]) {
                  fp++;
                }
                prevUserDeleted = fullPrevUnits.length - fp;
                const matchedUtf16 = fullPrevUnits.slice(0, fp).join("").length;
                const joinedAcrossPrefix =
                  fp < fullNextUnits.length &&
                  matchedUtf16 < effectivePrefix.length &&
                  matchedUtf16 + fullNextUnits[fp].length > effectivePrefix.length;
                inserted =
                  matchedUtf16 >= effectivePrefix.length || joinedAcrossPrefix
                    ? fullNext.slice(matchedUtf16)
                    : nextUser;
              }
            }
          }
        }
        const deleted = padDeleted + prevUserDeleted;
        const rustUnits = mobileChunk !== undefined ? [] : splitSinkUnits(this.rustText, richEditorSink);
        const rustLen = mobileChunk !== undefined ? mobileChunk.k : rustUnits.length;
        const canBufferActiveComposition =
          composed.length > 0 &&
          deleted <= rustLen &&
          !(mobileChunk !== undefined && deleted === rustLen && mobileChunk.bisected);
        if (canBufferActiveComposition) {
          let sent: string;
          if (deleted === 0) {
            sent = (this.rustText.length > 0 ? this.rustText : this.rustEmptied) + inserted;
          } else if (mobileChunk !== undefined) {
            const kept =
              deleted === rustLen
                ? ""
                : this.rustText.slice(
                    0,
                    this.rustText.length -
                      mobileChunk.fullUnits
                        .slice(mobileChunk.fullUnits.length - deleted)
                        .join("").length,
                  );
            sent = kept + inserted;
          } else {
            sent = rustUnits.slice(0, rustLen - deleted).join("") + inserted;
          }
          if (!wasComposing) {
            this.emit("composition", composed, sinkStart, sinkStart + composed.length);
            emittedNextComposition = true;
          }
          if (terminalSink) {
            const old = this.committedRustText;
            if (sent.startsWith(old)) {
              this.emit("change", sent);
              this.terminalSentText = sent;
            } else if (this.terminalSentText !== old) {
              // Keep SinkText.sent at pre-composition `old` in both live & buffered modes
              // while storing the shortened/rewritten `sent` locally until commit/blur.
              this.emit("change", old);
              this.terminalSentText = old;
            }
          } else if (
            mobileRich &&
            this.awaitingMobileRichRefill &&
            this.committedRustText.length === 0
          ) {
            // Wait until commit to emit `sink-append` so pre-refill context in Rust
            // is never clobbered by a provisional `change(sent)` while composing.
          } else {
            this.emit("change", sent);
          }
          this.rustText = sent;
          this.rustEmptied = "";
        } else {
          this.applySinkDiff(
            deleted,
            inserted,
            endCompositionIfFinished,
            forceBreakComposition,
            wasComposing,
          );
        }
      }
      endCompositionIfFinished();
      if (
        composed.length > 0 &&
        !emittedNextComposition &&
        (!wasComposing || prevCompositionEnded || previewChanged)
      ) {
        this.emit("composition", composed, sinkStart, sinkStart + composed.length);
      }
    } else {
      if (previewChanged) {
        this.emit("composition", composed, sinkStart, sinkStart + composed.length);
      } else if (wasComposing && composed.length === 0) {
        this.finishSinkCompositionAtCurrentText(sinkStart);
      }
    }
    if (composed.length === 0) {
      const pad = this.sinkPadLen();
      if (
        pad < SINK_PAD_MIN ||
        (this.rustText.length === 0 && this.rustEmptied.length === 0 && this.text !== SINK_PAD)
      ) {
        this.text = SINK_PAD + this.rustText;
        this.padLen = SINK_PAD_LEN;
        this.refresh();
        return;
      }
    }
    this.imeCursorKey = "";
    this.revealCaret = true;
    this.scheduleSize();
  }
  private finishSinkCompositionAtCurrentText(sinkStart: number): void {
    const terminalSink = !this.settings.multiline;
    const richEditorSink =
      this.settings.multiline && !this.settings.scrollbarVisible && this.settings.editActions === true;
    const emitEnd = (): void => {
      this.emit("composition", "", sinkStart, sinkStart);
    };
    if (terminalSink) {
      this.commitTerminalSink(this.rustText, true, emitEnd);
    } else if (
      richEditorSink &&
      !this.isDesktopSink() &&
      this.awaitingMobileRichRefill &&
      this.committedRustText.length === 0
    ) {
      const pendingAppend = this.rustText;
      emitEnd();
      if (pendingAppend.length > 0) {
        if (this.awaitingMobileRichRefill) {
          this.emit("sink-append", pendingAppend);
          this.rustText = pendingAppend;
          this.committedRustText = pendingAppend;
          this.rustEmptied = "";
        } else {
          const nextSent = this.rustText + pendingAppend;
          this.emit("change", nextSent);
          this.settleMobileRichSink(nextSent);
        }
      }
      return;
    } else if (this.tryCommitMobileRichReplacement(this.rustText, true, emitEnd)) {
      return;
    } else if (!this.tryCommitScalarCollision(this.rustText, richEditorSink, emitEnd)) {
      emitEnd();
      this.settleSinkAfterCommit(this.rustText, "", false);
    }
  }
  private measureMobileRichChunk(prefix: string, chunk: string): MobileRichChunkInfo {
    const full = prefix + chunk;
    const fullUnits = splitSinkUnits(full, true);
    if (chunk.length === 0) {
      return { k: 0, fullUnits, cutIndex: fullUnits.length, bisected: false };
    }
    let idx = fullUnits.length;
    let coveredUtf16 = 0;
    while (idx > 0 && coveredUtf16 < chunk.length) {
      idx -= 1;
      coveredUtf16 += fullUnits[idx].length;
    }
    return {
      k: fullUnits.length - idx,
      fullUnits,
      cutIndex: idx,
      bisected: coveredUtf16 > chunk.length,
    };
  }
  private commitTerminalSink(
    sent: string,
    wasComposing: boolean,
    finishCompositionOnce: () => void,
  ): void {
    const old = this.committedRustText;
    const oldChars = Array.from(old);
    const sentChars = Array.from(sent);
    let c = 0;
    const limit = Math.min(oldChars.length, sentChars.length);
    while (c < limit && oldChars[c] === sentChars[c]) {
      c++;
    }
    if (c === oldChars.length) {
      if (!wasComposing || sent !== this.terminalSentText) {
        this.emit("change", sent);
        this.terminalSentText = sent;
      }
      finishCompositionOnce();
    } else {
      const kept = oldChars.slice(0, c).join("");
      if (wasComposing) {
        if (this.terminalSentText !== old) {
          this.emit("change", old);
          this.terminalSentText = old;
        }
        finishCompositionOnce();
      }
      this.emit("change", kept);
      if (sent.length > kept.length) {
        this.emit("change", sent);
      }
      this.terminalSentText = sent;
    }
    this.rustText = sent;
    this.committedRustText = sent;
    this.rustEmptied = "";
  }
  private tryCommitMobileRichReplacement(
    sent: string,
    wasComposing: boolean,
    finishCompositionOnce: () => void,
  ): boolean {
    const richEditorSink =
      this.settings.multiline && !this.settings.scrollbarVisible && this.settings.editActions === true;
    if (!richEditorSink || this.isDesktopSink()) {
      return false;
    }
    const old = this.committedRustText;
    if (old.length === 0 || sent.length === 0 || sent.startsWith(old)) {
      return false;
    }
    const prefix = this.mobileParaPrefix;
    const fullOld = prefix + old;
    const fullSent = prefix + sent;
    const oldUnits = splitSinkUnits(fullOld, true);
    const sentUnits = splitSinkUnits(fullSent, true);
    let u = 0;
    const limit = Math.min(oldUnits.length, sentUnits.length);
    while (u < limit && oldUnits[u] === sentUnits[u]) {
      u++;
    }
    if (u >= oldUnits.length || u >= sentUnits.length) {
      return false;
    }
    // Defer scalar-prefix cluster collisions (e.g. "A👍🏽" -> "A👍") to
    // tryCommitScalarCollision because nsh-base sink_edit sees inserted == "".
    if (Array.from(oldUnits[u])[0] === Array.from(sentUnits[u])[0]) {
      return false;
    }
    const matchedUtf16 = oldUnits.slice(0, u).join("").length;
    const kept = matchedUtf16 >= prefix.length ? fullOld.slice(prefix.length, matchedUtf16) : "";
    const tail = matchedUtf16 >= prefix.length ? fullSent.slice(matchedUtf16) : sent;
    if (wasComposing) {
      if (this.rustText !== old) {
        this.emit("change", old);
      }
      finishCompositionOnce();
    }
    if (matchedUtf16 < prefix.length) {
      // Replacement spans a bisected prefix grapheme: empty sink.text to delete
      // the full bisected cluster back to matchedUtf16, then reinsert cleanly.
      const remainingPara = fullOld.slice(0, matchedUtf16);
      const joinedAcrossPrefix =
        u < sentUnits.length && matchedUtf16 + sentUnits[u].length > prefix.length;
      const reinsert = joinedAcrossPrefix ? fullSent.slice(matchedUtf16) : sent;
      this.emit("change", "");
      if (remainingPara.length > 0) {
        const refill = utf8Tail(remainingPara, SINK_CONTEXT_BYTES);
        this.mobileParaPrefix = remainingPara.slice(0, remainingPara.length - refill.length);
        const nextSent = refill + reinsert;
        this.emit("change", nextSent);
        this.settleMobileRichSink(nextSent);
      } else {
        this.mobileParaPrefix = "";
        this.awaitingMobileRichRefill = true;
        this.emit("sink-append", reinsert);
        this.rustText = reinsert;
        this.committedRustText = reinsert;
        this.rustEmptied = "";
      }
      return true;
    }
    if (tail !== "Backspace") {
      // Announce replacement range [kept.length, old.length) -> tail so
      // RichEditor::sink_edited does not match an emptied entry and corrupt text
      // (e.g. "i" -> "I", or "cat" -> "cut" with "cu" in sink.emptied).
      this.emit("sink-replace", tail, kept.length, old.length);
      this.emit("change", sent);
      this.settleMobileRichSink(sent);
    } else if (kept.length === 0) {
      const chunk = this.measureMobileRichChunk(this.mobileParaPrefix, old);
      this.emit("change", "");
      const remainingPara = chunk.fullUnits.slice(0, chunk.cutIndex).join("");
      if (remainingPara.length > 0) {
        const refill = utf8Tail(remainingPara, SINK_CONTEXT_BYTES);
        this.mobileParaPrefix = remainingPara.slice(0, remainingPara.length - refill.length);
        const nextSent = refill + tail;
        this.emit("change", nextSent);
        this.settleMobileRichSink(nextSent);
      } else {
        this.mobileParaPrefix = "";
        this.awaitingMobileRichRefill = true;
        this.emit("sink-append", tail);
        this.rustText = tail;
        this.committedRustText = tail;
        this.rustEmptied = "";
      }
    } else {
      this.emit("change", kept);
      this.settleMobileRichSink(kept);
      const nextSent = this.rustText + tail;
      this.emit("change", nextSent);
      this.settleMobileRichSink(nextSent);
    }
    return true;
  }
  private tryCommitScalarCollision(
    sent: string,
    richEditorSink: boolean,
    finishCompositionOnce: () => void,
  ): boolean {
    const old = this.committedRustText;
    if (old.length === 0 || sent.startsWith(old)) {
      return false;
    }
    const prefix = richEditorSink && !this.isDesktopSink() ? this.mobileParaPrefix : "";
    const fullOld = prefix + old;
    const fullSent = prefix + sent;
    const oldUnits = splitSinkUnits(fullOld, richEditorSink);
    const sentUnits = splitSinkUnits(fullSent, richEditorSink);
    let u = 0;
    const limit = Math.min(oldUnits.length, sentUnits.length);
    while (u < limit && oldUnits[u] === sentUnits[u]) {
      u++;
    }
    if (
      richEditorSink &&
      !this.isDesktopSink() &&
      prefix.length === 0 &&
      u === 0 &&
      oldUnits.length > 0 &&
      sentUnits.length > 0 &&
      sentUnits[0].length > oldUnits[0].length &&
      sentUnits[0].startsWith(oldUnits[0])
    ) {
      // Unknown pre-context before unit 0 (e.g. "🇸" + "b"*124 -> "🇸\u0301"):
      // delete only trailing units while preserving unit 0 and its unknown
      // prefix, then append the extension onto unit 0.
      this.emit("change", oldUnits[0]);
      finishCompositionOnce();
      this.settleMobileRichSink(oldUnits[0]);
      this.emit("change", sent);
      this.settleMobileRichSink(sent);
      return true;
    }
    if (
      u < oldUnits.length &&
      u < sentUnits.length &&
      Array.from(oldUnits[u])[0] === Array.from(sentUnits[u])[0]
    ) {
      // nsh-base's sink_edit computes a scalar common prefix ("A👍🏽" vs "A👍" or
      // "Aक्ष" vs "Aक्"), which deletes the entire first cluster via Backspace.
      // Split into pure unit deletion (old -> kept) followed by inserting tail.
      const matchedUtf16 = oldUnits.slice(0, u).join("").length;
      const kept =
        matchedUtf16 >= prefix.length ? fullOld.slice(prefix.length, matchedUtf16) : "";
      const tail = matchedUtf16 >= prefix.length ? fullSent.slice(matchedUtf16) : sent;
      this.emit("change", kept);
      finishCompositionOnce();
      if (richEditorSink && this.isDesktopSink()) {
        if (kept.length > 0) {
          this.emit("change", "");
        }
        this.rustText = "";
        this.committedRustText = "";
        this.rustEmptied = "";
        this.emit("change", tail);
        this.settleSinkAfterCommit(tail, tail, false);
      } else if (richEditorSink && !this.isDesktopSink()) {
        if (kept.length === 0) {
          const remainingPara = fullOld.slice(0, matchedUtf16);
          const joinedAcrossPrefix =
            matchedUtf16 < prefix.length &&
            u < sentUnits.length &&
            matchedUtf16 + sentUnits[u].length > prefix.length;
          const reinsert = joinedAcrossPrefix ? fullSent.slice(matchedUtf16) : tail;
          if (remainingPara.length > 0) {
            const refill = utf8Tail(remainingPara, SINK_CONTEXT_BYTES);
            this.mobileParaPrefix = remainingPara.slice(0, remainingPara.length - refill.length);
            const nextSent = refill + reinsert;
            this.emit("change", nextSent);
            this.settleMobileRichSink(nextSent);
          } else {
            this.mobileParaPrefix = "";
            this.awaitingMobileRichRefill = true;
            this.emit("sink-append", reinsert);
            this.rustText = reinsert;
            this.committedRustText = reinsert;
            this.rustEmptied = "";
          }
        } else {
          this.settleMobileRichSink(kept);
          const nextSent = this.rustText + tail;
          this.emit("change", nextSent);
          this.settleMobileRichSink(nextSent);
        }
      } else {
        this.emit("change", sent);
        this.settleSinkAfterCommit(sent, tail, false);
      }
      return true;
    }
    return false;
  }
  private settleMobileRichSink(sent: string): void {
    // Mobile RichEditor (Os::Android) matches nsh-base Sink::holds(context):
    //   (before.ends_with(context) && (before.is_empty() || !context.is_empty()))
    //     || (!before.is_empty() && context.ends_with(before))
    // Refilling to the 128-byte paragraph tail only on trailing "\n", >256 bytes,
    // or !holds(context).
    const hasNl = sent.includes("\n");
    const afterLastNl = hasNl ? sent.slice(sent.lastIndexOf("\n") + 1) : sent;
    if (sent.endsWith("\n")) {
      this.rustText = "";
      this.committedRustText = "";
      this.mobileParaPrefix = "";
      this.awaitingMobileRichRefill = false;
      this.rustEmptied = "";
      return;
    }
    const fullPara = hasNl ? afterLastNl : this.mobileParaPrefix + sent;
    const context = utf8Tail(fullPara, SINK_CONTEXT_BYTES);
    const holdsContext =
      (sent.endsWith(context) && (sent.length === 0 || context.length > 0)) ||
      (sent.length > 0 && context.endsWith(sent));
    if (utf8ByteLength(sent) > SINK_BYTE_LIMIT || !holdsContext) {
      this.mobileParaPrefix = fullPara.slice(0, fullPara.length - context.length);
      this.rustText = context;
      this.committedRustText = context;
      this.rustEmptied = "";
      return;
    }
    this.mobileParaPrefix = hasNl ? "" : fullPara.slice(0, fullPara.length - sent.length);
    this.rustText = sent;
    this.committedRustText = sent;
    this.rustEmptied = "";
  }
  private settleSinkAfterCommit(sent: string, inserted: string, deferReset: boolean): void {
    const terminalSink = !this.settings.multiline;
    const richEditorSink =
      this.settings.multiline && !this.settings.scrollbarVisible && this.settings.editActions === true;
    if (terminalSink) {
      this.rustText = sent;
      this.terminalSentText = sent;
      if (!deferReset) {
        this.committedRustText = sent;
      }
      this.rustEmptied = "";
      return;
    }
    if (richEditorSink && !this.isDesktopSink()) {
      if (deferReset) {
        this.rustText = sent;
        this.rustEmptied = "";
        return;
      }
      this.settleMobileRichSink(sent);
      return;
    }
    if (deferReset) {
      this.rustText = sent;
      this.rustEmptied = "";
      return;
    }
    // Desktop RichEditor (Os::Linux) empties sink on newline, >256 bytes, or pure
    // deletion that actually removed characters from already-committed rustText.
    const deletedCommittedInRich =
      richEditorSink &&
      this.isDesktopSink() &&
      sent.length < this.committedRustText.length &&
      this.committedRustText.startsWith(sent);
    const shouldResetToEmpty =
      utf8ByteLength(sent) > SINK_BYTE_LIMIT ||
      (richEditorSink && (inserted.includes("\n") || sent.includes("\n"))) ||
      deletedCommittedInRich;
    if (shouldResetToEmpty) {
      this.emit("change", "");
      this.rustText = "";
      this.committedRustText = "";
      this.rustEmptied = "";
    } else {
      this.rustText = sent;
      this.committedRustText = sent;
      this.rustEmptied = "";
    }
  }
  private applySinkDiff(
    deleted: number,
    inserted: string,
    endCompositionIfFinished?: () => void,
    forceBreakComposition?: () => void,
    wasComposing: boolean = false,
  ): void {
    const terminalSink = !this.settings.multiline;
    const richEditorSink =
      this.settings.multiline && !this.settings.scrollbarVisible && this.settings.editActions === true;
    const mobileRich = richEditorSink && !this.isDesktopSink();
    let finishedEnded = false;
    const finishCompositionOnce = (): void => {
      if (!finishedEnded) {
        finishedEnded = true;
        endCompositionIfFinished?.();
      }
    };
    let forcedEnded = false;
    const breakCompositionOnce = (): void => {
      if (!forcedEnded) {
        forcedEnded = true;
        if (forceBreakComposition !== undefined) {
          forceBreakComposition();
        } else {
          finishCompositionOnce();
        }
      }
    };
    if (deleted > 0) {
      const mobileChunk = mobileRich
        ? this.measureMobileRichChunk(this.mobileParaPrefix, this.rustText)
        : undefined;
      const rustUnits = mobileChunk !== undefined ? [] : splitSinkUnits(this.rustText, richEditorSink);
      const k = mobileChunk !== undefined ? mobileChunk.k : rustUnits.length;
      if (k === 0) {
        this.rustEmptied = "";
        if (
          terminalSink &&
          (wasComposing || this.terminalSentText.length > 0 || this.committedRustText.length > 0)
        ) {
          this.commitTerminalSink("", wasComposing, breakCompositionOnce);
        } else if (mobileRich && wasComposing && this.committedRustText.length > 0) {
          // A prior active-composition frame buffered sink.held = Some("") in Rust
          // while sink.text remained committedRustText. Breaking composition flushes
          // that held "" (deleting committedRustText and refilling from mobileParaPrefix).
          const committedChunk = this.measureMobileRichChunk(
            this.mobileParaPrefix,
            this.committedRustText,
          );
          breakCompositionOnce();
          const remainingAfterCommitted = committedChunk.fullUnits
            .slice(0, committedChunk.cutIndex)
            .join("");
          const refill = utf8Tail(remainingAfterCommitted, SINK_CONTEXT_BYTES);
          this.mobileParaPrefix = remainingAfterCommitted.slice(
            0,
            remainingAfterCommitted.length - refill.length,
          );
          this.rustText = refill;
          this.committedRustText = refill;
          this.applySinkDiff(deleted, inserted, undefined, undefined, false);
          return;
        } else {
          // nsh-base (Editor/RichEditor/Terminal) ignores Backspace while composing,
          // so break any prior composition before sending document Backspace keys.
          breakCompositionOnce();
          if (wasComposing) {
            this.committedRustText = "";
          }
          if (terminalSink) {
            this.terminalSentText = "";
          }
        }
        for (let i = 0; i < deleted; i++) {
          this.emit("key", "Backspace");
        }
        if (mobileRich) {
          this.awaitingMobileRichRefill = true;
        }
        if (inserted.length > 0) {
          if (mobileRich) {
            this.emit("sink-append", inserted);
            this.rustText = inserted;
            this.committedRustText = inserted;
            this.rustEmptied = "";
          } else {
            this.emit("change", inserted);
            this.settleSinkAfterCommit(inserted, inserted, false);
          }
        }
        return;
      }
      if (deleted <= k) {
        const kept =
          mobileChunk !== undefined
            ? deleted === k
              ? ""
              : this.rustText.slice(
                  0,
                  this.rustText.length -
                    mobileChunk.fullUnits
                      .slice(mobileChunk.fullUnits.length - deleted)
                      .join("").length,
                )
            : rustUnits.slice(0, k - deleted).join("");
        const sent = inserted.length > 0 ? kept + inserted : kept;
        if (terminalSink) {
          this.commitTerminalSink(sent, wasComposing, finishCompositionOnce);
          return;
        }
        if (
          mobileChunk !== undefined &&
          deleted === k &&
          (inserted.length === 0 || mobileChunk.bisected)
        ) {
          // Fall through to Mobile RichEditor's 128-byte refill path below (including
          // bisected clusters where change("") deletes the whole cluster cleanly).
        } else {
          if (this.tryCommitMobileRichReplacement(sent, wasComposing, finishCompositionOnce)) {
            return;
          }
          if (this.tryCommitScalarCollision(sent, richEditorSink, finishCompositionOnce)) {
            return;
          }
          this.emit("change", sent);
          finishCompositionOnce();
          this.settleSinkAfterCommit(sent, inserted, false);
          return;
        }
      }
      if (mobileChunk !== undefined) {
        // Mobile RichEditor immediately refills sink.text from the remaining current
        // paragraph after change(""), deleting any bisected grapheme at cutIndex as a whole.
        this.emit("change", "");
        this.rustText = "";
        this.committedRustText = "";
        this.rustEmptied = "";
        breakCompositionOnce();
        let rem = deleted - k;
        let remainingPara = mobileChunk.fullUnits.slice(0, mobileChunk.cutIndex).join("");
        while (rem > 0 && remainingPara.length > 0) {
          const refill = utf8Tail(remainingPara, SINK_CONTEXT_BYTES);
          const remPrefix = remainingPara.slice(0, remainingPara.length - refill.length);
          const chunkInfo = this.measureMobileRichChunk(remPrefix, refill);
          if (rem < chunkInfo.k) {
            const remUtf16 = chunkInfo.fullUnits
              .slice(chunkInfo.fullUnits.length - rem)
              .join("").length;
            const kept = refill.slice(0, refill.length - remUtf16);
            this.mobileParaPrefix = remPrefix;
            this.rustText = refill;
            this.committedRustText = refill;
            const sent = inserted.length > 0 ? kept + inserted : kept;
            if (
              inserted.length > 0 &&
              (this.tryCommitMobileRichReplacement(sent, false, (): void => {}) ||
                this.tryCommitScalarCollision(sent, true, (): void => {}))
            ) {
              return;
            }
            this.emit("change", sent);
            this.settleMobileRichSink(sent);
            return;
          }
          rem -= chunkInfo.k;
          remainingPara = chunkInfo.fullUnits.slice(0, chunkInfo.cutIndex).join("");
          this.emit("change", "");
        }
        if (remainingPara.length > 0) {
          const refill = utf8Tail(remainingPara, SINK_CONTEXT_BYTES);
          this.mobileParaPrefix = remainingPara.slice(0, remainingPara.length - refill.length);
          if (inserted.length > 0) {
            const sent = refill + inserted;
            this.emit("change", sent);
            this.settleMobileRichSink(sent);
          } else {
            this.rustText = refill;
            this.committedRustText = refill;
          }
          return;
        }
        this.mobileParaPrefix = "";
        this.awaitingMobileRichRefill = true;
        for (let i = 0; i < rem; i++) {
          this.emit("key", "Backspace");
        }
        if (inserted.length > 0) {
          this.emit("sink-append", inserted);
          this.rustText = inserted;
          this.committedRustText = inserted;
          this.rustEmptied = "";
        }
        return;
      }
      if (terminalSink && wasComposing) {
        this.commitTerminalSink("", true, breakCompositionOnce);
      } else {
        this.emit("change", "");
        this.rustText = "";
        this.committedRustText = "";
        this.terminalSentText = "";
        this.rustEmptied = "";
        breakCompositionOnce();
      }
      const rem = deleted - k;
      for (let i = 0; i < rem; i++) {
        this.emit("key", "Backspace");
      }
      if (inserted.length > 0) {
        const base = this.rustText.length > 0 ? this.rustText : this.rustEmptied;
        const sent = base + inserted;
        this.emit("change", sent);
        this.settleSinkAfterCommit(sent, inserted, false);
      }
      return;
    }
    if (inserted.length > 0) {
      if (mobileRich && this.awaitingMobileRichRefill && this.committedRustText.length === 0) {
        const appended = (this.rustText.length > 0 ? this.rustText : this.rustEmptied) + inserted;
        finishCompositionOnce();
        if (this.awaitingMobileRichRefill) {
          this.emit("sink-append", appended);
          this.rustText = appended;
          this.committedRustText = appended;
          this.rustEmptied = "";
        } else {
          const nextSent = this.rustText + appended;
          this.emit("change", nextSent);
          this.settleMobileRichSink(nextSent);
        }
        return;
      }
      const base = this.rustText.length > 0 ? this.rustText : this.rustEmptied;
      const sent = base + inserted;
      if (terminalSink) {
        this.commitTerminalSink(sent, wasComposing, finishCompositionOnce);
        return;
      }
      if (
        wasComposing &&
        (this.tryCommitMobileRichReplacement(sent, true, finishCompositionOnce) ||
          this.tryCommitScalarCollision(sent, richEditorSink, finishCompositionOnce))
      ) {
        return;
      }
      this.emit("change", sent);
      finishCompositionOnce();
      this.settleSinkAfterCommit(sent, inserted, false);
      return;
    }
    finishCompositionOnce();
  }
  submit(event?: SubmitEvent): void {
    if (!this.settings.blurOnSubmit) {
      event?.keepEditableState();
    }
    this.emit("submit");
  }
  private scheduleSize(): void {
    if (this.sizePending || this.closed) {
      return;
    }
    this.sizePending = true;
    this.editorUIContext().postFrameCallback(new EditorSizeCallback(this));
  }
  measureSize(): void {
    this.sizePending = false;
    if (this.closed || !this.context.isActive()) {
      return;
    }
    const rect: RectResult | null | undefined =
      this.settings.multiline && !this.settings.secure
        ? this.area.getTextContentRect()
        : this.line.getTextContentRect();
    if (
      rect === undefined ||
      rect === null ||
      !Number.isFinite(rect.width) ||
      !Number.isFinite(rect.height)
    ) {
      return;
    }
    const ui = this.editorUIContext();
    const width = ui.px2vp(rect.width);
    const height = ui.px2vp(rect.height);
    if (width !== this.contentWidth || height !== this.contentHeight) {
      const oldHeight = this.editorHeight();
      this.contentWidth = width;
      this.contentHeight = height;
      this.emit("size", "", 0, 0, width, height);
      if ((this.preview.length === 0 || this.testComposing) && oldHeight !== this.editorHeight()) {
        this.refresh();
        return;
      }
      this.scrolled();
    }
    if (
      this.pendingSelection !== undefined &&
      this.pendingSelectionVersion === this.userContextVersion &&
      !this.isSink()
    ) {
      const target = this.pendingSelection;
      this.pendingSelection = undefined;
      const start = Math.max(0, Math.min(this.text.length, target[0]));
      const end = Math.max(start, Math.min(this.text.length, target[1]));
      this.selStart = start;
      this.selEnd = end;
      this.applyEditorSelection(start, end);
    }
    if (this.pendingScroll !== undefined) {
      const command = this.pendingScroll;
      this.pendingScroll = undefined;
      this.scroller.scrollTo({
        xOffset: command.x,
        yOffset: command.y,
        animation: command.animated,
      });
      this.scrolled();
    }
    if (this.focused) {
      const controller: TextContentControllerBase =
        this.settings.multiline && !this.settings.secure ? this.area : this.line;
      const caret: CaretOffset | null | undefined = controller.getCaretOffset();
      if (
        caret === undefined ||
        caret === null ||
        !Number.isFinite(caret.x) ||
        !Number.isFinite(caret.y)
      ) {
        return;
      }
      const rawLines: number | null | undefined = controller.getTextContentLineCount();
      const lines =
        rawLines !== undefined && rawLines !== null && Number.isFinite(rawLines) && rawLines > 0
          ? rawLines
          : 1;
      const lineHeight = height > 0 ? height / lines : this.settings.fontSize * 1.2;
      let x = ui.px2vp(caret.x);
      let y = ui.px2vp(caret.y);
      if (this.settings.multiline && !this.settings.secure) {
        let offset = this.scroller.currentOffset();
        if (!this.isSink() && this.revealCaret) {
          const top = offset.yOffset;
          const bottom = top + this.settings.height;
          if (y < top || y + lineHeight > bottom) {
            this.scroller.scrollTo({
              xOffset: 0,
              yOffset: Math.max(0, y < top ? y : y + lineHeight - this.settings.height),
              animation: false,
            });
            offset = this.scroller.currentOffset();
          }
        }
        x -= offset.xOffset;
        y -= offset.yOffset;
      }
      this.revealCaret = false;
      if (this.isImeCursorSink()) {
        this.syncImeCursor(ui);
      }
      if (
        caret.index !== this.caretIndex ||
        x !== this.caretX ||
        y !== this.caretY ||
        lineHeight !== this.caretHeight
      ) {
        this.caretIndex = caret.index;
        this.caretX = x;
        this.caretY = y;
        this.caretHeight = lineHeight;
        this.emit("caret", "", caret.index, caret.index, 1.5, lineHeight, x, y);
      }
    }
  }
  private syncImeCursor(ui: UIContext): void {
    const frame = this.node.getFrameNode();
    if (!frame) {
      return;
    }
    let x = Number.NaN;
    let y = Number.NaN;
    try {
      const pos = frame.getPositionToScreenWithTransform();
      x = Number(pos.x);
      y = Number(pos.y);
    } catch {
      try {
        const pos = frame.getPositionToScreen();
        x = Number(pos.x);
        y = Number(pos.y);
      } catch {
        return;
      }
    }
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      return;
    }
    const left = Math.round(ui.vp2px(x));
    const top = Math.round(ui.vp2px(y));
    const width = Math.max(1, Math.round(ui.vp2px(this.settings.width)));
    const height = Math.max(1, Math.round(ui.vp2px(this.settings.height)));
    const key = `${left},${top},${width},${height}`;
    if (key === this.imeCursorKey) {
      return;
    }
    this.imeCursorKey = key;
    try {
      inputMethod
        .getController()
        .updateCursor({ left, top, width, height })
        .catch((): void => {});
    } catch {}
  }
  private pushUndoState(snapshot: string): void {
    if (this.undoStack.length > 0 && this.undoStack[this.undoStack.length - 1] === snapshot) {
      return;
    }
    this.undoStack.push(snapshot);
    if (this.undoStack.length > 64) {
      this.undoStack.shift();
    }
    this.redoStack.length = 0;
  }
  private applyProgrammaticText(next: string, caret: number): void {
    const clamped = Math.max(0, Math.min(next.length, caret));
    this.selStart = clamped;
    this.selEnd = clamped;
    this.text = next;
    this.userContextVersion += 1;
    this.pendingSelection = undefined;
    this.emit("change", next);
    this.selection(clamped, clamped);
    this.refresh();
    this.applyEditorSelection(clamped, clamped);
  }
  markMenuInteraction(): void {
    if (this.menuInteractTimer >= 0) {
      clearTimeout(this.menuInteractTimer);
      this.menuInteractTimer = -1;
    }
    this.menuInteracting = true;
  }
  clearMenuInteraction(): void {
    if (this.menuInteractTimer >= 0) {
      clearTimeout(this.menuInteractTimer);
      this.menuInteractTimer = -1;
    }
    this.menuInteracting = false;
  }
  scheduleClearMenuInteraction(): void {
    if (this.menuInteractTimer >= 0) {
      clearTimeout(this.menuInteractTimer);
    }
    // Clear shortly after TouchType.Up so drag-out releases cannot leave the
    // editor unable to blur while still absorbing the press-induced blur.
    this.menuInteractTimer = setTimeout((): void => {
      this.menuInteractTimer = -1;
      this.menuInteracting = false;
    }, 60);
  }
  private blurForced = false;
  private focusRefreshed = false;
  private heldBlurGen?: number;

  private settleMenuBlur(gen: number): void {
    onDesktopMenusClosed((): void => {
      if (this.closed || this.heldBlurGen !== gen) {
        return;
      }
      // ArkUI can restore keyboard focus one frame after the menu has
      // disappeared. Coalesce that handoff with the held blur, keeping
      // explicit focus changes immediate and independent of the frame clock.
      setTimeout((): void => {
        if (this.closed || this.heldBlurGen !== gen) {
          return;
        }
        if (isDesktopMenuOpen()) {
          this.settleMenuBlur(gen);
          return;
        }
        this.heldBlurGen = undefined;
        if (this.focused && this.focusGen === gen && !this.focusRefreshed) {
          this.forceBlur();
        }
      }, 32);
    });
  }
  blurFromOther(nextUi: UIContext): void {
    if (!this.focused || this.closed) {
      return;
    }
    this.clearMenuInteraction();
    // Only call stopEditing() when focus moves across distinct window UIContexts
    // (e.g. PC MainWindow <-> SubWindow). Within the same UIContext (such as
    // tapping between two inputs on Phone), ArkUI transfers focus directly and
    // calling stopEditing() would prematurely dismiss the mobile soft keyboard.
    if (this.editorUIContext() !== nextUi) {
      this.stopEditingAndForceBlur();
      return;
    }
    this.forceBlur();
  }
  private stopEditingAndForceBlur(): void {
    const ctrl: TextAreaController | TextInputController =
      this.settings.multiline && !this.settings.secure ? this.area : this.line;
    const hadNativePreview = this.preview.length > 0 && !this.testComposing;
    const prevUpdating = this.updating;
    this.updating = true;
    try {
      if (hadNativePreview) {
        try {
          ctrl.clearPreviewText();
        } catch {}
      }
      try {
        ctrl.stopEditing();
      } catch {}
    } finally {
      this.updating = prevUpdating;
    }
    if (hadNativePreview) {
      this.refresh();
    }
    if (this.focused || this.preview.length > 0) {
      this.forceBlur();
    }
  }
  /** A blur NSH or another editor asked for: never held back by an open menu. */
  private forceBlur(): void {
    this.blurForced = true;
    try {
      this.emit("blur");
    } finally {
      this.blurForced = false;
    }
  }
  emit(
    kind: string,
    text = "",
    start = 0,
    end = 0,
    width = 0,
    height = 0,
    x = 0,
    y = 0,
    html?: string | null,
    files?: string | null,
    image?: string | null,
    imageTooLarge?: number | null,
    pastedFiles?: string | null,
  ): void {
    if (
      !this.attached ||
      this.closed ||
      !this.context.isActive() ||
      (this.updating && kind !== "focus" && kind !== "blur")
    ) {
      closePastedFilesFds(pastedFiles);
      return;
    }
    if (kind === "blur" && !this.blurForced && this.menuInteracting) {
      this.clearMenuInteraction();
      this.requestEditorFocus();
      return;
    }
    if (
      kind === "blur" &&
      !this.blurForced &&
      (isDesktopMenuOpen() || this.heldBlurGen === this.focusGen)
    ) {
      this.focusRefreshed = false;
      if (this.heldBlurGen !== this.focusGen) {
        this.heldBlurGen = this.focusGen;
        this.settleMenuBlur(this.focusGen);
      }
      return;
    }
    if (kind === "focus") {
      this.focusRefreshed = true;
      this.clearMenuInteraction();
      const previous = activeEditorsByContext.get(this.context);
      if (previous && previous !== this) {
        previous.blurFromOther(this.editorUIContext());
      }
      activeEditorsByContext.set(this.context, this);
      const wasFocused = this.focused;
      this.focused = true;
      this.imeCursorKey = "";
      if (!wasFocused) {
        this.focusGen += 1;
        this.explicitSelectionAfterFocusGen = 0;
        if (this.settings.selectTextOnFocus && !this.isSink() && this.text.length > 0) {
          if (this.pointerFocusing) {
            this.pendingSelectAllGen = this.pointerSuppressSelect ? 0 : this.focusGen;
          } else {
            this.pendingSelectAllGen = this.focusGen;
            this.scheduleSelectAllOnFocus(this.focusGen);
          }
        } else {
          this.pendingSelectAllGen = 0;
        }
      } else if (
        this.pendingSelectAllGen === this.focusGen &&
        this.explicitSelectionAfterFocusGen !== this.focusGen &&
        !this.pointerActive &&
        !this.pointerSuppressSelect &&
        this.settings.selectTextOnFocus &&
        !this.isSink() &&
        this.text.length > 0
      ) {
        // Native onFocus arrived after programmatic command("focus"); re-apply
        // select-all post-frame so ArkUI's default caret placement does not win.
        this.scheduleSelectAllOnFocus(this.focusGen);
      }
      if (this.isSink() && this.preview.length === 0) {
        this.pinSinkCaret();
      }
      this.caretIndex = -1;
      this.scheduleSize();
    } else if (kind === "blur") {
      if (activeEditorsByContext.get(this.context) === this) {
        activeEditorsByContext.delete(this.context);
      }
      if (this.focused) {
        this.focusGen += 1;
      }
      const hadPreview = this.preview.length > 0;
      const savedPreviewStart = this.previewStart;
      const wasTestComposing = this.testComposing;
      this.focused = false;
      this.preview = "";
      this.previewStart = 0;
      this.testComposing = false;
      this.undoWipedSnapshot = "";
      this.pointerFocusing = false;
      this.pointerActive = false;
      this.pointerMoved = false;
      this.pointerSuppressSelect = false;
      this.pendingSelectAllGen = 0;
      this.explicitSelectionAfterFocusGen = 0;
      this.pendingSelection = undefined;
      this.imeCursorKey = "";
      this.consumedPasteKey = false;
      this.closeEditMenu();
      this.caretIndex = -1;
      if (hadPreview && this.isSink()) {
        const sinkStart = Math.max(
          0,
          Math.min(this.text.length, savedPreviewStart) - this.sinkPadLen(),
        );
        const prevUpdating = this.updating;
        this.updating = false;
        try {
          this.finishSinkCompositionAtCurrentText(sinkStart);
        } finally {
          this.updating = prevUpdating;
        }
        if (
          this.sinkPadLen() < SINK_PAD_MIN ||
          (this.rustText.length === 0 && this.rustEmptied.length === 0 && this.text !== SINK_PAD)
        ) {
          this.text = SINK_PAD + this.rustText;
          this.padLen = SINK_PAD_LEN;
        }
      }
      this.awaitingMobileRichRefill = false;
      if (hadPreview) {
        if (!wasTestComposing) {
          try {
            if (this.settings.multiline && !this.settings.secure) {
              this.area.clearPreviewText();
            } else {
              this.line.clearPreviewText();
            }
          } catch {}
        }
        this.refresh();
      }
      this.scheduleSize();
    }
    const response = this.context.editorEvent(
      this.settings.targetId,
      new EditorEvent(
        this,
        kind,
        text,
        start,
        end,
        width,
        height,
        x,
        y,
        html,
        files,
        image,
        imageTooLarge,
        pastedFiles,
      ),
    );
    if (response.accepted) {
      this.count = response.count;
    }
  }
  appeared(): void {
    this.scheduleSize();
    this.appearedPending = true;
    this.autoFocus();
  }
  private autoFocus(): void {
    if (this.sdkBusy || !this.attached || this.closed || !this.context.isActive()) {
      return;
    }
    if (
      this.appearedPending &&
      ((!this.focusedOnce && this.settings.autoFocus) || this.focusRequested)
    ) {
      this.focusedOnce = true;
      this.focusRequested = false;
      this.requestEditorFocus();
    }
  }
  private requestEditorFocus(): void {
    const id = `nsh-editor-${this.settings.targetId}`;
    try {
      if (this.context.requestFocus) {
        this.context.requestFocus(id);
        return;
      }
      this.editorUIContext().getFocusController().requestFocus(id);
    } catch {}
  }
  command(command: EditorCommand): void {
    if (command.kind === "focus") {
      this.focusRequested = true;
      this.requestEditorFocus();
      if (!this.focused) {
        this.emit("focus");
      }
    } else if (command.kind === "blur") {
      this.focusRequested = false;
      this.stopEditingAndForceBlur();
    } else if (command.kind === "scroll") {
      if (this.settings.multiline && !this.settings.secure) {
        this.revealCaret = false;
        this.pendingScroll = command;
        this.scheduleSize();
      }
    } else if (command.kind === "selection") {
      if (this.isSink()) {
        const base = this.rustText.length > 0 ? this.rustText : this.rustEmptied;
        const start = Math.max(0, Math.min(base.length, command.start));
        const end = Math.max(start, Math.min(base.length, command.end));
        this.sinkSelStart = start;
        this.sinkSelEnd = end;
        return;
      }
      const start = Math.max(0, Math.min(this.text.length, command.start));
      const end = Math.max(start, Math.min(this.text.length, command.end));
      this.explicitSelectionAfterFocusGen = this.focusGen;
      this.pendingSelectAllGen = 0;
      this.selStart = start;
      this.selEnd = end;
      this.userContextVersion += 1;
      this.pendingSelection = [start, end];
      this.pendingSelectionVersion = this.userContextVersion;
      this.applyEditorSelection(start, end);
      this.emit("selection", "", start, end);
      this.imeCursorKey = "";
      this.revealCaret = true;
      this.scheduleSize();
    } else if (command.kind === "select-all") {
      if (this.isSink()) {
        this.emit("edit-action", "selectAll");
        return;
      }
      const end = this.text.length;
      this.selStart = 0;
      this.selEnd = end;
      this.userContextVersion += 1;
      this.pendingSelection = [0, end];
      this.pendingSelectionVersion = this.userContextVersion;
      this.applyEditorSelection(0, end);
      this.emit("selection", "", 0, end);
      this.imeCursorKey = "";
      this.revealCaret = true;
      this.scheduleSize();
    } else if (command.kind === "insert") {
      this.insertText(command.text ?? "", true);
    } else if (command.kind === "commit-composition") {
      this.commitComposition(command.start !== 0);
    } else if (command.kind === "compose") {
      this.testCompose(command.text ?? "");
    } else if (command.kind === "paste-insert") {
      this.applyingPaste = true;
      try {
        this.insertText(command.text ?? "", true);
      } finally {
        this.applyingPaste = false;
      }
    } else if (command.kind === "type") {
      if (!this.canEdit() || this.closed) {
        return;
      }
      let typed = command.text ?? "";
      if (digitsOnly(this.settings.keyboard)) {
        typed = typed.replace(/\D/g, "");
      }
      if (typed.length > 0) {
        this.editKey(typed);
        this.insertText(typed);
      }
    } else if (command.kind === "backspace") {
      this.deleteBackward();
    } else if (command.kind === "return-newline") {
      if (!this.canEdit() || this.closed) {
        return;
      }
      this.editKey("Enter");
      this.insertText("\n");
    } else if (command.kind === "return") {
      this.submit();
      if (this.settings.blurOnSubmit) {
        this.stopEditingAndForceBlur();
      }
    } else if (command.kind === "cursor") {
      if (this.focused && this.isImeCursorSink()) {
        this.imeCursorKey = "";
        this.scheduleSize();
      }
    } else if (command.kind === "copy" || command.kind === "cut") {
      if (this.isSink()) {
        this.emit("edit-action", command.kind);
        return;
      }
      const start = Math.min(this.text.length, this.selStart);
      const end = Math.min(this.text.length, Math.max(start, this.selEnd));
      if (end > start && !this.settings.secure) {
        const selected = this.text.slice(start, end);
        writeClipboardPlainText(selected);
        if (command.kind === "cut" && this.canEdit()) {
          this.pushUndoState(this.text);
          const next = this.text.slice(0, start) + this.text.slice(end);
          this.applyProgrammaticText(next, start);
        }
      }
    } else if (command.kind === "undo") {
      if (this.isSink()) {
        this.emit("edit-action", "undo");
        return;
      }
      if (this.canEdit() && this.undoStack.length > 0) {
        const previous = this.undoStack.pop()!;
        this.redoStack.push(this.text);
        this.applyProgrammaticText(previous, previous.length);
      }
    } else if (command.kind === "redo") {
      if (this.isSink()) {
        this.emit("edit-action", "redo");
        return;
      }
      if (this.canEdit() && this.redoStack.length > 0) {
        const next = this.redoStack.pop()!;
        this.undoStack.push(this.text);
        this.applyProgrammaticText(next, next.length);
      }
    } else if (command.kind === "open-edit-menu") {
      this.openEditMenu(command.x, command.y, command.width, command.height, command.actions ?? []);
    } else if (command.kind === "close-edit-menu") {
      this.closeEditMenu();
    } else {
      throw new Error(`Unsupported editor command '${command.kind}'`);
    }
  }
  commitComposition(discardComposed = false): void {
    if (this.closed || this.preview.length === 0) {
      return;
    }
    const composed = this.preview;
    const start = Math.max(0, Math.min(this.text.length, this.previewStart));
    const wasTest = this.testComposing;
    this.preview = "";
    this.previewStart = 0;
    this.testComposing = false;
    if (!wasTest) {
      try {
        if (this.settings.multiline && !this.settings.secure) {
          this.area.clearPreviewText();
        } else {
          this.line.clearPreviewText();
        }
      } catch {}
    }
    if (this.isSink()) {
      this.undoWipedSnapshot = "";
      const sinkStart = Math.max(0, start - this.sinkPadLen());
      if (!discardComposed && composed.length > 0) {
        this.applySinkDiff(
          0,
          composed,
          (): void => {
            this.emit("composition", "", sinkStart, sinkStart);
          },
          undefined,
          true,
        );
        if (wasTest) {
          this.text = SINK_PAD + this.rustText;
          this.padLen = SINK_PAD_LEN;
        }
      } else {
        this.emit("composition", "", sinkStart, sinkStart);
        this.settleSinkAfterCommit(this.rustText, "", false);
      }
      if (
        this.sinkPadLen() < SINK_PAD_MIN ||
        (this.rustText.length === 0 && this.rustEmptied.length === 0 && this.text !== SINK_PAD)
      ) {
        this.text = SINK_PAD + this.rustText;
        this.padLen = SINK_PAD_LEN;
      }
      this.refresh();
      this.scheduleSize();
      return;
    }
    if (discardComposed) {
      // Rust already holds a newer controlled value (e.g. Send cleared the input)
      // that flushes synchronously when we end composition below.
      this.refresh();
      this.emit("composition", "", start, start);
      this.scheduleSize();
      return;
    }
    const planned = this.planEdit(start, start, composed, false);
    const prev = this.text;
    const caret = Math.max(0, Math.min(planned.text.length, planned.caret));
    this.text = planned.text;
    this.selStart = caret;
    this.selEnd = caret;
    this.userContextVersion += 1;
    this.pendingSelection = undefined;
    if (planned.text !== prev) {
      this.pushUndoState(prev);
    }
    this.refresh();
    this.applyEditorSelection(caret, caret);
    if (planned.text !== prev) {
      this.emit("change", planned.text);
    }
    this.emit("composition", "", caret, caret);
    this.emit("selection", "", caret, caret);
    this.scheduleSize();
  }
  private testCompose(composed: string): void {
    if (!this.canEdit() || this.closed) {
      return;
    }
    const wasComposing = this.preview.length > 0;
    if (this.isSink()) {
      const base = this.rustText.length > 0 ? this.rustText : this.rustEmptied;
      const padLen = this.sinkPadLen();
      const sinkStart = wasComposing
        ? Math.max(0, Math.min(this.text.length, this.previewStart) - padLen)
        : base.length;
      this.preview = composed;
      this.previewStart = composed.length > 0 ? padLen + sinkStart : 0;
      this.testComposing = composed.length > 0;
      const end = sinkStart + composed.length;
      if (composed.length > 0) {
        this.emit("composition", composed, sinkStart, end);
      } else if (wasComposing) {
        this.emit("composition", "", sinkStart, sinkStart);
      }
      this.refresh();
      this.scheduleSize();
      return;
    }
    const start = wasComposing
      ? Math.max(0, Math.min(this.text.length, this.previewStart))
      : Math.max(0, Math.min(this.text.length, Math.min(this.selStart, this.selEnd)));
    if (!wasComposing && this.selStart !== this.selEnd) {
      const selStart = Math.max(0, Math.min(this.text.length, Math.min(this.selStart, this.selEnd)));
      const selEnd = Math.max(selStart, Math.min(this.text.length, Math.max(this.selStart, this.selEnd)));
      this.text = this.text.slice(0, selStart) + this.text.slice(selEnd);
      this.selStart = selStart;
      this.selEnd = selStart;
    }
    this.preview = composed;
    this.previewStart = composed.length > 0 ? start : 0;
    this.testComposing = composed.length > 0;
    const end = start + composed.length;
    if (composed.length > 0) {
      this.emit("composition", composed, start, end);
    } else if (wasComposing) {
      this.emit("composition", "", start, start);
    }
    this.refresh();
    this.applyEditorSelection(end, end);
    this.scheduleSize();
  }
  insertText(inserted: string, normalizePaste = false): void {
    if (!this.canEdit() || this.closed) {
      return;
    }
    if (this.preview.length > 0) {
      this.commitComposition();
    }
    if (this.isSink()) {
      this.undoWipedSnapshot = "";
      if (this.sinkSelStart !== undefined && this.sinkSelEnd !== undefined) {
        const base = this.rustText.length > 0 ? this.rustText : this.rustEmptied;
        const start = Math.max(0, Math.min(base.length, this.sinkSelStart));
        const end = Math.max(start, Math.min(base.length, this.sinkSelEnd));
        this.sinkSelStart = undefined;
        this.sinkSelEnd = undefined;
        const nextRust = base.slice(0, start) + inserted + base.slice(end);
        if (nextRust !== base || inserted.length > 0) {
          this.mobileParaPrefix = "";
          this.emit("change", nextRust);
          this.settleSinkAfterCommit(nextRust, inserted, false);
          this.text = SINK_PAD + this.rustText;
          this.padLen = SINK_PAD_LEN;
          this.refresh();
        }
        return;
      }
      if (inserted.length > 0) {
        this.applySinkDiff(0, inserted);
        this.text = SINK_PAD + this.rustText;
        this.padLen = SINK_PAD_LEN;
        this.refresh();
      }
      return;
    }
    const controller: TextContentControllerBase =
      this.settings.multiline && !this.settings.secure ? this.area : this.line;
    const prev = this.text;
    const start = Math.min(prev.length, this.selStart);
    const end = Math.min(prev.length, Math.max(start, this.selEnd));
    const planned = this.planEdit(start, end, inserted, normalizePaste);
    if (!planned.changed) {
      return;
    }
    const next = planned.text;
    const caret = Math.max(0, Math.min(next.length, planned.caret));
    this.selStart = caret;
    this.selEnd = caret;
    this.pushUndoState(prev);
    this.text = next;
    this.pendingSelection = undefined;
    if (!this.applyingPaste) {
      this.userContextVersion += 1;
    }
    this.updating = true;
    try {
      if (next === prev.slice(0, start) + planned.clipped + prev.slice(end)) {
        if (end > start) {
          controller.deleteText({ start, end });
        }
        if (planned.clipped.length > 0) {
          controller.addText(planned.clipped, { offset: start });
        }
      }
      if (this.settings.multiline && !this.settings.secure) {
        this.area.setTextSelection(caret, caret);
      } else {
        this.line.setTextSelection(caret, caret);
      }
    } catch {
    } finally {
      this.updating = false;
    }
    this.emit("change", next);
    this.selection(caret, caret);
    this.refresh();
    this.applyEditorSelection(caret, caret);
  }
  deleteBackward(): void {
    if (!this.canEdit() || this.closed) {
      return;
    }
    if (this.isSink()) {
      this.undoWipedSnapshot = "";
      this.applySinkDiff(1, "");
      if (this.preview.length === 0 && this.sinkPadLen() < SINK_PAD_MIN) {
        this.text = SINK_PAD + this.rustText;
        this.padLen = SINK_PAD_LEN;
        this.refresh();
      }
      return;
    }
    this.editKey("Backspace");
    const controller: TextContentControllerBase =
      this.settings.multiline && !this.settings.secure ? this.area : this.line;
    const start = Math.min(this.text.length, this.selStart);
    const end = Math.min(this.text.length, Math.max(start, this.selEnd));
    let delStart = start;
    if (end === start && start > 0) {
      const before = Array.from(this.text.slice(0, start));
      const popped = before.pop() ?? "";
      delStart = start - popped.length;
    }
    if (end === delStart) {
      return;
    }
    const next = this.text.slice(0, delStart) + this.text.slice(end);
    this.selStart = delStart;
    this.selEnd = delStart;
    this.updating = true;
    try {
      controller.deleteText({ start: delStart, end });
      if (this.settings.multiline && !this.settings.secure) {
        this.area.setTextSelection(delStart, delStart);
      } else {
        this.line.setTextSelection(delStart, delStart);
      }
    } catch {
    } finally {
      this.updating = false;
    }
    if (this.text !== next) {
      this.pushUndoState(this.text);
      this.text = next;
      this.userContextVersion += 1;
      this.pendingSelection = undefined;
      this.emit("change", next);
    }
    this.selection(delStart, delStart);
    this.refresh();
  }
  chooseEditAction(action: string): void {
    this.clearMenuInteraction();
    if (!this.focused) {
      this.requestEditorFocus();
    }
    if (this.closed || !this.context.isActive()) {
      this.closeEditMenu();
      return;
    }
    if (action === "paste") {
      // Start reading while the paste button's temporary security grant is active,
      // before disposing the overlay ComponentContent.
      const dataPromise = startClipboardRead(this.settings.pasteMaxSize ?? undefined);
      this.closeEditMenu();
      if (dataPromise !== undefined) {
        this.enqueuePaste(dataPromise, undefined, true);
      } else {
        if (this.isSink()) {
          this.resetMobileRichForPaste();
        }
        this.emit("edit-action", "paste");
      }
      return;
    }
    this.closeEditMenu();
    this.emit("edit-action", action);
  }
  private openEditMenu(
    x: number,
    y: number,
    width: number,
    height: number,
    actions: string[],
  ): void {
    this.closeEditMenu();
    if (this.closed || !this.context.isActive()) {
      return;
    }
    const hasClip = hasClipboardData();
    const filtered = actions.filter((a: string): boolean => a !== "paste" || hasClip);
    if (filtered.length === 0) {
      return;
    }
    const ui = this.editorUIContext();
    const content = new ComponentContent<EditMenuParams>(
      ui,
      wrapBuilder(editMenuBuilder),
      {
        entry: this,
        x,
        y,
        width,
        height,
        actions: filtered,
      },
      { nestingBuilderSupported: true },
    );
    this.editMenuContent = content;
    this.editMenuUi = ui;
    try {
      ui.getOverlayManager().addComponentContent(content);
    } catch {
      if (this.editMenuContent === content) {
        this.editMenuContent = undefined;
        this.editMenuUi = undefined;
      }
      try {
        content.dispose();
      } catch {}
    }
  }
  private closeEditMenu(): void {
    const content = this.editMenuContent;
    const ui = this.editMenuUi ?? this.editorUIContext();
    if (!content) {
      return;
    }
    this.editMenuContent = undefined;
    this.editMenuUi = undefined;
    try {
      ui.getOverlayManager().removeComponentContent(content);
    } catch {}
    try {
      content.dispose();
    } catch {}
  }
  private release(): void {
    this.closeEditMenu();
    try {
      this.node.dispose();
      this.disposed = true;
      quarantinedEditors.delete(this);
    } catch (error) {
      quarantinedEditors.add(this);
      throw new Error(String(error));
    }
  }
  dispose(cleanup: NshRuntimeContext = this.context): void {
    if (this.disposed) {
      return;
    }
    this.clearMenuInteraction();
    if (activeEditorsByContext.get(this.context) === this) {
      activeEditorsByContext.delete(this.context);
    }
    this.closed = true;
    this.awaitingMobileRichRefill = false;
    try {
      if (!this.retired) {
        if (!cleanup.retireNativeNode(this.settings.targetId)) {
          throw new Error("Native editor retirement was rejected");
        }
        this.retired = true;
      }
      if (this.sdkBusy) {
        this.disposePending = true;
      } else {
        this.release();
      }
    } catch (error) {
      quarantinedEditors.add(this);
      throw new Error(`Native editor retirement failed: ${String(error)}`);
    }
  }
}

function retryQuarantinedEditors(context: NshRuntimeContext): void {
  for (const entry of Array.from(quarantinedEditors)) {
    try {
      entry.dispose(context);
    } catch {}
  }
}

class EditorBuildCallback extends FrameCallback {
  private build: (timeLeft: number) => void;
  constructor(build: (timeLeft: number) => void) {
    super();
    this.build = build;
  }
  onIdle(timeLeft: number): void {
    this.build(timeLeft);
  }
}

export class NativeEditors implements EditorsDriver {
  private pending: Map<number, EditorSettings> = new Map();
  private scheduled: boolean = false;
  private create(state: EditorSettings, context: NshRuntimeContext): EditorEntry {
    this.pending.delete(state.targetId);
    const entry = new EditorEntry(state, context);
    // Publish before build because SDK callbacks can synchronously retire the target.
    this.entries.set(state.targetId, entry);
    try {
      entry.create();
    } catch (error) {
      if (this.entries.get(state.targetId) === entry) this.entries.delete(state.targetId);
      throw error instanceof Error ? error : new Error(String(error));
    }
    return entry;
  }
  private schedule(context: NshRuntimeContext): void {
    if (this.scheduled || this.pending.size === 0 || !context.isActive()) return;
    this.scheduled = true;
    const callback = new EditorBuildCallback((timeLeft: number): void => {
      this.scheduled = false;
      if (!context.isActive()) return;
      // Allow at least one editor to progress on a busy frame. Leave the rest of
      // the interval to ArkUI to present and process the next input.
      const until = Date.now() + Math.min(3, timeLeft / 1000000);
      try {
        for (const state of this.pending.values()) {
          this.create(state, context);
          if (Date.now() >= until || !context.isActive()) break;
        }
      } finally {
        this.schedule(context);
      }
    });
    try {
      const first = this.pending.values().next().value as EditorSettings | undefined;
      const ui =
        first?.windowId != null && context.getWindowUIContext
          ? (context.getWindowUIContext(first.windowId) ?? context.getUIContext())
          : context.getUIContext();
      ui.postFrameCallback(callback);
    } catch (error) {
      this.scheduled = false;
      throw error instanceof Error ? error : new Error(String(error));
    }
  }
  private entries: Map<number, EditorEntry> = new Map();
  remove(ids: number[], context: NshRuntimeContext): void {
    retryQuarantinedEditors(context);
    for (const id of ids) {
      this.pending.delete(id);
      this.entries.get(id)?.dispose(context);
      this.entries.delete(id);
    }
  }
  update(states: EditorSettings[], commands: EditorCommand[], context: NshRuntimeContext): void {
    retryQuarantinedEditors(context);
    for (const state of states) {
      if (!context.isActive()) {
        throw new Error("NSH SDK session is inactive");
      }
      const entry = this.entries.get(state.targetId);
      if (entry) {
        entry.update(state);
      } else if (state.belowViewport && !state.autoFocus) {
        this.pending.set(state.targetId, state);
      } else {
        this.create(state, context);
      }
    }
    for (const command of commands) {
      const pending = this.pending.get(command.targetId);
      const entry = pending ? this.create(pending, context) : this.entries.get(command.targetId);
      entry?.command(command);
    }
    this.schedule(context);
  }
  dispose(context: NshRuntimeContext): void {
    this.pending.clear();
    activeEditorsByContext.delete(context);
    retryQuarantinedEditors(context);
    let failure: Error | undefined;
    for (const id of Array.from(this.entries.keys())) {
      const entry = this.entries.get(id)!;
      try {
        entry.dispose(context);
        this.entries.delete(id);
      } catch (error) {
        failure ??= new Error(String(error));
      }
    }
    if (failure) {
      throw failure;
    }
  }
}
