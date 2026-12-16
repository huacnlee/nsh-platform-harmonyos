import { expect, open, test } from "nsh/test";

test("HarmonyBridge reports device metadata, shows a toast and prepares an image", async () => {
  const app = await open("./App.tsx");
  if (app.shows("id:device-bridge")) {
    await app.waitFor("text:/^.+ · .+ \\(API [1-9][0-9]+\\)$/");
    expect(app.shows("text:/^Bundle: [a-zA-Z0-9.]+ [|] OS: .+/")).toBe(true);
    expect(app.shows("text:/^cacheDir: .+cache$/")).toBe(true);
  } else {
    await app.waitFor("host · unknown  (API 0)");
  }
  await app.press("Show Native ArkTS Toast");
  await app.waitFor("Toast shown via uiContext.getPromptAction().showToast");
  await app.press("Encode Sample Image (JPEG 80%)");
  await app.waitFor("Prepared image/png (1×1, 69 bytes)");
  expect(app.shows("HarmonyOS Extensions Bridge")).toBe(true);
});
