import { createAnimatedValue, mount, ScreenEffect, ShaderEffect, signal, Text, View } from "nsh";

const greenToRed = "fn shade(uv: vec2f) -> vec4f { return sample_content(uv).grba; }";
const swap = "fn shade(uv: vec2f) -> vec4f { return sample_content(uv).bgra; }";

function MountedRadial() {
  const opacity = createAnimatedValue(0.5);
  return (
    <View
      testID="radial"
      style={{
        height: 64,
        opacity,
        maskImage: "radial-gradient(circle, transparent 30%, black 70%)",
      }}
    >
      <View style={{ flex: 1, backgroundColor: "#00f" }}>
        <View
          testID="radialEdge"
          style={{ position: "absolute", left: 0, top: 0, width: 8, height: 8 }}
        />
      </View>
    </View>
  );
}

function App() {
  const screen = signal(false);
  const mask = signal(true);
  const visible = signal(true);
  const mounted = signal(false);
  const grad = () => (mask() ? "linear-gradient(to right, black, transparent)" : "none");
  return (
    <View testID="root" style={{ flex: 1, paddingTop: 64, backgroundColor: "#fff" }}>
      <View testID="bandSlot" style={{ height: 64 }}>
        <ShaderEffect
          testID="band"
          source={greenToRed}
          style={{
            flex: 1,
            visibility: visible() ? "visible" : "hidden",
            maskImage: grad(),
          }}
        >
          <View style={{ flex: 1, backgroundColor: "#0f0" }} />
        </ShaderEffect>
      </View>
      <View testID="box" style={{ height: 64, maskImage: grad() }}>
        <View style={{ flex: 1, backgroundColor: "#00f" }}>
          <View
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              top: 64,
              height: 24,
              backgroundColor: "#000",
            }}
          />
        </View>
      </View>
      <View testID="gap" style={{ height: 24 }} />
      <View testID="zeroSlot" style={{ height: 12, justifyContent: "center" }}>
        <View style={{ height: 0, maskImage: grad() }}>
          <View
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              top: -6,
              height: 12,
              backgroundColor: "#000",
            }}
          />
        </View>
      </View>
      <View
        testID="leaf"
        style={{
          height: 24,
          backgroundColor: "#f00",
          backgroundImage: mounted()
            ? "linear-gradient(to bottom, #0000ff, #0002ff)"
            : "none",
          maskImage: grad(),
        }}
      />
      <View style={{ flexDirection: "row", height: 32 }}>
        <View testID="roundVisible" style={{ flex: 1, borderRadius: 24, maskImage: grad() }}>
          <View style={{ flex: 1, backgroundColor: "#f00" }}>
            <View
              testID="roundVisibleCorner"
              style={{ position: "absolute", left: 2, top: 2, width: 2, height: 2 }}
            />
          </View>
        </View>
        <View
          testID="roundClipped"
          style={{ flex: 1, borderRadius: 24, overflow: "hidden", maskImage: grad() }}
        >
          <View style={{ flex: 1, backgroundColor: "#f00" }}>
            <View
              testID="roundClippedCorner"
              style={{ position: "absolute", left: 2, top: 2, width: 2, height: 2 }}
            />
          </View>
        </View>
      </View>
      <View style={{ flexDirection: "row" }}>
        <View testID="screen" style={{ flex: 1, height: 44 }} onPress={() => screen.set(!screen())}>
          <Text>{screen() ? "Reset" : "Swap"}</Text>
        </View>
        <View testID="mask" style={{ flex: 1, height: 44 }} onPress={() => mask.set(!mask())}>
          <Text>{mask() ? "Unmask" : "Mask"}</Text>
        </View>
      </View>
      <View style={{ flexDirection: "row" }}>
        <View testID="vis" style={{ flex: 1, height: 44 }} onPress={() => visible.set(!visible())}>
          <Text>{visible() ? "Hide" : "Show"}</Text>
        </View>
        <View testID="mount" style={{ flex: 1, height: 44 }} onPress={() => mounted.set(!mounted())}>
          <Text>{mounted() ? "Unmount" : "Mount"}</Text>
        </View>
      </View>
      {mounted() ? <MountedRadial /> : null}
      {screen() ? <ScreenEffect source={swap} /> : null}
    </View>
  );
}

mount(App);
