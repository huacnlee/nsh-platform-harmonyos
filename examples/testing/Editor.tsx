import { type InputRef, mount, platform, Text, View } from "nsh";
import { Editor, type EditorRef, Input } from "nsh/base";

function App() {
  let plain: InputRef | undefined;
  let editor: EditorRef | undefined;
  return (
    <View testID={platform.name} style={{ flex: 1, paddingTop: 60, paddingHorizontal: 24, gap: 10 }}>
      <Editor testID="doc" accessibilityLabel="Probe document" defaultValue={"A😀中\nLine two\nEnd"}
        ref={(ref) => { editor = ref; }} style={{ height: 150 }} />
      <View testID="select" style={{ height: 40 }} onPress={() => {
        editor?.setSelections([{ anchor: { line: 0, column: 1 }, head: { line: 1, column: 4 } }]);
      }}>
        <Text>Select range</Text>
      </View>
      <View testID="replace" style={{ height: 40 }} onPress={() => editor?.insert("abc")}>
        <Text>Replace</Text>
      </View>
      <Input testID="plain" accessibilityLabel="Plain text"
        ref={(ref) => { plain = ref; }} style={{ height: 40, borderWidth: 1 }} />
      <View testID="insert" style={{ height: 40 }} onPress={() => plain?.insertText("你好 NSH")}>
        <Text>Insert text</Text>
      </View>
    </View>
  );
}

mount(App);
