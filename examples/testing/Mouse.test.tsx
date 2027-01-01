import { expect, open, test } from "nsh/test";

test("primary taps and desktop auxiliary clicks are distinct", async () => {
  const app = await open("./Mouse.tsx");
  if (app.shows("id:desktop")) {
    await app.rightClick("id:aux");
    await app.waitFor("Result: up-right,aux-right");
    await app.rightClick("id:context");
    await app.waitFor("Result: up-right,aux-right,context,up-right");
  } else {
    await app.press("id:aux");
    await app.waitFor("Result: press");
  }
  expect(app.shows("text:/unexpected/")).toBe(false);
});

test("shortcuts preserve pointer focus until a navigation key", async () => {
  const app = await open("./Mouse.tsx");
  await app.press("id:aux");
  await app.waitFor("Modality: pointer");
  await app.keyboard.press("ctrl+c");
  await app.keyboard.press("ctrl+k");
  await app.waitFor("text:/shortcut/");
  await app.keyboard.press("ctrl+alt+shift+k");
  await app.waitFor("text:/shortcut,chord/");
  expect(app.shows("Modality: pointer")).toBe(true);
  await app.keyboard.press("shift+right");
  await app.waitFor("Modality: keyboard");
});
