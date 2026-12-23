import { type AccessibilityNode, expect, open, test } from "nsh/test";

function documentText(node: AccessibilityNode | null): string | undefined {
  if (!node) return;
  if (node.label === "Probe document") return node.value ?? undefined;
  for (const child of node.children) {
    const value = documentText(child);
    if (value !== undefined) return value;
  }
}

test("the editor exposes the document across a multiline UTF-16 replacement", async () => {
  const app = await open("./Editor.tsx");
  await app.press("id:select");
  expect(documentText(app.accessibility())).toBe("A😀中\nLine two\nEnd");
  await app.press("id:replace");
  await app.waitUntil(() => documentText(app.accessibility()) === "Aabc two\nEnd");
  await app.type("id:plain", "OK");
  expect(app.value("id:plain")).toBe("OK");
});

test("insertText updates the input and HarmonyOS renders a PNG", async () => {
  const app = await open("./Editor.tsx");
  await app.press("id:insert");
  await app.waitUntil(() => app.value("id:plain") === "你好 NSH");
  // The headless runner has no window to capture.
  if (app.shows("id:harmonyos")) {
    const png = await app.screenshot();
    expect(Array.from(png.slice(0, 8))).toEqual([137, 80, 78, 71, 13, 10, 26, 10]);
  }
});
