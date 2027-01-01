import { inputModality, keymap, mount, platform, signal, Text, View } from "nsh";

function App() {
  const events = signal<string[]>([]);
  const record = (event: string) => events.update((log) => [...log, event]);
  keymap.bind("ctrl+k", () => record("shortcut"));
  keymap.bind("ctrl+alt+shift+k", () => record("chord"));
  return (
    <View style={{ flex: 1, paddingTop: 64 }} testID={platform.os === "linux" ? "desktop" : "mobile"}>
      <Text>{`Result: ${events().join(",")}`}</Text>
      <Text>{`Modality: ${inputModality() ?? "none"}`}</Text>
      <View testID="aux" style={{ height: 60 }}
        onPress={() => record("press")}
        onMouseUp={(e) => record(`up-${e.button}`)}
        onAuxClick={(e) => record(`aux-${e.button}`)}>
        <Text>Click here</Text>
      </View>
      <View testID="context" style={{ height: 60 }}
        onContextMenu={() => record("context")}
        onMouseUp={(e) => record(`up-${e.button}`)}
        onAuxClick={() => record("unexpected")}>
        <Text>Open menu</Text>
      </View>
    </View>
  );
}

mount(App);
