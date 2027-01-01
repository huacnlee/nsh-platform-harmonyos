import { mount, signal, Text, View } from "nsh";

function Responder() {
  const events = signal<string[]>([]);
  const record = (event: string) => events.update((log) => [...log, event]);
  return (
    <View style={{ flex: 1, padding: 48 }}>
      <Text testID="events">{events().join(",")}</Text>
      <View onMoveShouldSetResponder={() => true} onResponderRelease={() => record("release")}>
        <View
          testID="button"
          style={{ height: 100, backgroundColor: "#2563eb" }}
          onPressDown={() => record("down")}
          onPressUp={() => record("up")}
          onPress={() => record("tap")}
          onLongPress={() => record("held")}
        />
      </View>
      <View
        testID="plain"
        style={{ height: 48, backgroundColor: "#112233" }}
        activeStyle={{ backgroundColor: "#aa2233" }}
      />
      <Text>
        Open <Text
          testID="link"
          onPress={() => record("link")}
          style={{ color: "#112233" }}
          activeStyle={{ color: "#aa2233" }}
        >details</Text>
      </Text>
    </View>
  );
}

mount(Responder);
