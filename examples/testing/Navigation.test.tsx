import { expect, open, test } from "nsh/test";

test("push and pop report ordered transition events on the detail page", async () => {
  const app = await open("./Navigation.tsx");
  await app.press("id:open");
  await app.waitFor("text:Events: start:false,end:false");
  await app.press("id:close");
  await app.waitFor("text:Events: start:false,end:false,start:true,end:true");
  expect(app.shows("id:open")).toBe(true);
});

test("UI zoom scales layout and keeps native presses aligned", async () => {
  const app = await open("./Navigation.tsx", { uiScale: 1.5 });
  await app.waitFor("id:open");
  expect(app.layout("id:open")!.width).toBe(150);
  await app.press("id:open");
  await app.waitFor("id:close");
});
