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
