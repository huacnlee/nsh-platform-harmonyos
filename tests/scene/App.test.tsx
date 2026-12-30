// Run with nsh test tests/scene --target harmonyos on an unlocked device.
// Device test. The controls still respond when the composited picture is missing.
import { type App, expect, open, test } from "nsh/test";
import { inflateSync } from "zlib";

// Read RGB triplets from the 8-bit PNG returned by the HarmonyOS driver.
// Only undo the filters through the lowest requested row.
async function expectCenters(app: App, checks: [string, number[], number?][]) {
  await app.wait(600);
  const png = await app.screenshot();
  const data = new DataView(png.buffer, png.byteOffset, png.byteLength);
  const width = data.getUint32(16);
  const bpp = png[25] === 6 ? 4 : 3;
  const scale = width / app.layout("id:root")!.width;
  const points = checks.map(([selector, expected, dy = 0]) => {
    const box = app.layout(selector)!;
    return {
      x: Math.round((box.x + box.width / 2) * scale) * bpp,
      y: Math.round((box.y + box.height / 2) * scale) + dy,
      expected,
    };
  });
  const maxX = Math.max(...points.map((p) => p.x));
  const maxY = Math.max(...points.map((p) => p.y));
  const compressed = new Uint8Array(png.length);
  let size = 0;
  for (let at = 8; at < png.length; at += 12 + data.getUint32(at)) {
    if (data.getUint32(at + 4) !== 0x49444154) continue; // IDAT
    const length = data.getUint32(at);
    compressed.set(png.subarray(at + 8, at + 8 + length), size);
    size += length;
  }
  const raw = inflateSync(compressed.subarray(0, size));
  const stride = width * bpp + 1;
  for (let row = 0; row <= maxY; row++) {
    if (row % 64 === 63) await app.wait(0);
    const start = row * stride + 1;
    const filter = raw[start - 1];
    if (!filter) continue;
    for (let i = start; i <= start + maxX + 2; i++) {
      const a = i >= start + bpp ? raw[i - bpp] : 0;
      const b = row ? raw[i - stride] : 0;
      const c = row && i >= start + bpp ? raw[i - stride - bpp] : 0;
      const da = Math.abs(b - c), db = Math.abs(a - c), dc = Math.abs(a + b - 2 * c);
      const paeth = da <= db && da <= dc ? a : db <= dc ? b : c;
      raw[i] += filter === 1 ? a : filter === 2 ? b : filter === 3 ? (a + b) >> 1 : paeth;
    }
  }
  for (const { x, y, expected } of points) {
    const at = y * stride + 1 + x;
    for (let i = 0; i < 3; i++) expect(Math.abs(raw[at + i] - expected[i])).toBeLessThan(8);
  }
}

test("a masked shader survives screen capture and reuse of a static input", async () => {
  const app = await open("./App.tsx");
  await app.waitFor("Swap");
  await expectCenters(app, [
    ["id:bandSlot", [255, 128, 128]],
    ["id:box", [128, 128, 255]],
    ["id:gap", [255, 255, 255]],
    ["id:zeroSlot", [255, 255, 255], -1],
    ["id:zeroSlot", [255, 255, 255], 0],
    ["id:zeroSlot", [255, 255, 255], 1],
    ["id:leaf", [255, 128, 128]],
    ["id:roundVisibleCorner", [255, 0, 0]],
    ["id:roundVisible", [255, 128, 128]],
    ["id:roundClippedCorner", [255, 255, 255]],
    ["id:roundClipped", [255, 128, 128]],
  ]);
  await app.press("id:screen");
  await app.waitFor("Reset");
  await expectCenters(app, [
    ["id:bandSlot", [128, 128, 255]],
    ["id:box", [255, 128, 128]],
    ["id:gap", [255, 255, 255]],
    ["id:zeroSlot", [255, 255, 255], -1],
    ["id:zeroSlot", [255, 255, 255], 0],
    ["id:zeroSlot", [255, 255, 255], 1],
    ["id:leaf", [128, 128, 255]],
    ["id:roundVisibleCorner", [0, 0, 255]],
    ["id:roundVisible", [128, 128, 255]],
    ["id:roundClippedCorner", [255, 255, 255]],
    ["id:roundClipped", [128, 128, 255]],
  ]);
  await app.press("id:screen");
  await app.waitFor("Swap");
  await expectCenters(app, [
    ["id:bandSlot", [255, 128, 128]],
    ["id:box", [128, 128, 255]],
    ["id:gap", [255, 255, 255]],
    ["id:zeroSlot", [255, 255, 255], -1],
    ["id:zeroSlot", [255, 255, 255], 0],
    ["id:zeroSlot", [255, 255, 255], 1],
    ["id:leaf", [255, 128, 128]],
    ["id:roundVisibleCorner", [255, 0, 0]],
    ["id:roundVisible", [255, 128, 128]],
    ["id:roundClippedCorner", [255, 255, 255]],
    ["id:roundClipped", [255, 128, 128]],
  ]);
  await app.press("id:mask");
  await app.waitFor("Mask");
  await expectCenters(app, [
    ["id:bandSlot", [255, 0, 0]],
    ["id:box", [0, 0, 255]],
    ["id:gap", [0, 0, 0]],
    ["id:zeroSlot", [0, 0, 0]],
    ["id:leaf", [255, 0, 0]],
    ["id:roundVisibleCorner", [255, 0, 0]],
    ["id:roundVisible", [255, 0, 0]],
    ["id:roundClippedCorner", [255, 255, 255]],
    ["id:roundClipped", [255, 0, 0]],
  ]);
  await app.press("id:mask");
  await app.waitFor("Unmask");
  await expectCenters(app, [
    ["id:bandSlot", [255, 128, 128]],
    ["id:box", [128, 128, 255]],
    ["id:gap", [255, 255, 255]],
    ["id:zeroSlot", [255, 255, 255], -1],
    ["id:zeroSlot", [255, 255, 255], 0],
    ["id:zeroSlot", [255, 255, 255], 1],
    ["id:leaf", [255, 128, 128]],
    ["id:roundVisibleCorner", [255, 0, 0]],
    ["id:roundVisible", [255, 128, 128]],
    ["id:roundClippedCorner", [255, 255, 255]],
    ["id:roundClipped", [255, 128, 128]],
  ]);
  await app.press("id:vis");
  await app.waitFor("Show");
  await expectCenters(app, [["id:bandSlot", [255, 255, 255]]]);
  await app.press("id:vis");
  await app.waitFor("Hide");
  await expectCenters(app, [["id:bandSlot", [255, 128, 128]]]);
  await app.press("id:mount");
  await app.waitFor("Unmount");
  await expectCenters(app, [
    ["id:leaf", [128, 128, 255]],
    ["id:radial", [255, 255, 255]],
    ["id:radialEdge", [128, 128, 255]],
  ]);
}, 90_000);
