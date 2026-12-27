import { expect, open, test } from "nsh/test";

test("push and pop report ordered transition events on the detail page", async () => {
  const app = await open("./Navigation.tsx");
  await app.press("id:open");
  await app.waitFor("text:Events: start:false,end:false");
  await app.press("id:close");
  await app.waitFor("text:Events: start:false,end:false,start:true,end:true");
  expect(app.shows("id:open")).toBe(true);
});

test("pushing a page focuses its custom view and preserves the covered page selection", async () => {
  const app = await open("./Navigation.tsx");
  await app.press("id:select-quote");
  await app.waitFor("text:Selection: Quoted text | DetailFocus: false");
  await app.press("id:open");
  await app.waitFor("text:Selection: Quoted text | DetailFocus: true");
  await app.press("id:close");
  await app.waitFor("text:Events: start:false,end:false,start:true,end:true");
  expect(app.shows("text:Selection: Quoted text | DetailFocus: false")).toBe(true);
});

test("UI zoom scales layout and keeps native presses aligned", async () => {
  const app = await open("./Navigation.tsx", { uiScale: 1.5 });
  await app.waitFor("id:open");
  // Mounted frames snap to whole physical pixels (e.g. 488 / 3.25 = 150.1538 on 3.25x displays).
  expect(Math.abs(app.layout("id:open")!.width - 150)).toBeLessThanOrEqual(1);
  await app.press("id:open");
  await app.waitFor("id:close");
});
