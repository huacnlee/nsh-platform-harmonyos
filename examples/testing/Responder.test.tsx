import { expect, open, test } from "nsh/test";

test("a move responder ends the press once before release and leaves the next tap intact", async () => {
  const app = await open("./Responder.tsx");
  await app.drag("id:button", { x: 40, y: 0 });
  await app.waitFor("text:/release/");
  expect(app.texts("id:events")).toEqual(["down,up,release"]);
  await app.press("id:button");
  await app.waitFor("text:/tap/");
  expect(app.texts("id:events")).toEqual(["down,up,release,down,up,tap"]);
});
