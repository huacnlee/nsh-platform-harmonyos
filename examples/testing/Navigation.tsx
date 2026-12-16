import { mount, signal, Text, View } from "nsh";
import { createNavStack, NavPage, NavStack } from "nsh/base";

function App() {
  const nav = createNavStack<"root" | "detail">(["root"]);
  const events = signal<string[]>([]);
  const record = (name: string, closing: boolean) =>
    events.update((log) => [...log, `${name}:${closing}`]);
  return (
    <View style={{ flex: 1, paddingTop: 48 }}>
      <Text>{`Events: ${events().join(",")}`}</Text>
      <NavStack state={nav} style={{ flex: 1 }}>
        {(route) => route === "root" ? (
          <NavPage title="Home" onTransitionStart={(e) => record("root", e.closing)}>
            <View testID="open" style={{ width: 100, height: 48 }} onPress={() => nav.push("detail")}>
              <Text>Open page</Text>
            </View>
          </NavPage>
        ) : (
          <NavPage title="Detail" animation="fade"
            onTransitionStart={(e) => record("start", e.closing)}
            onTransitionEnd={(e) => record("end", e.closing)}
            onGestureCancel={(e) => record("cancel", e.closing)}>
            <View testID="close" style={{ height: 48 }} onPress={() => nav.pop()}>
              <Text>Close page</Text>
            </View>
          </NavPage>
        )}
      </NavStack>
    </View>
  );
}

mount(App);
