//! Shared touch gestures and keyboard commands for the hdc and attached agents.
//! The upstream Agent owns the held pointer between this call and drop.
use nsh_core::geometry::{Point, Points};
use nsh_testing::agent::{FRAME, Key, LANDING, drag_path};

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) enum Touch {
    Down,
    Move,
    Up,
}

pub(crate) fn drag_and_hold(
    from: Point<Points>,
    to: Point<Points>,
    options: nsh_testing::DragOptions,
    send: impl Fn(Touch, Point<Points>) -> Result<(), String>,
) -> Result<(), String> {
    send(Touch::Down, from)?;
    std::thread::sleep(options.hold.unwrap_or(LANDING));
    if from == to {
        return Ok(());
    }
    for at in drag_path(from, to) {
        send(Touch::Move, at)?;
        std::thread::sleep(FRAME);
    }
    Ok(())
}

pub(crate) fn edit_key(key: Key) -> &'static str {
    match key {
        Key::Return => "return",
        Key::Backspace => "backspace",
        Key::SelectAll => "select-all",
    }
}

pub(crate) fn hardware_keys(keys: &str) -> Result<String, String> {
    let codes = key_codes(keys)?
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!("codes:{codes}"))
}

fn key_codes(keys: &str) -> Result<Vec<u32>, String> {
    let mut result = Vec::new();
    for part in keys.to_ascii_lowercase().split('+') {
        let code = match part {
            "mod" | "ctrl" | "control" => 2072,
            "shift" => 2047,
            "alt" => 2045,
            "meta" | "super" => 2076,
            "enter" | "return" => 2054,
            "backspace" => 2055,
            "delete" => 2071,
            "escape" | "esc" => 2070,
            "tab" => 2049,
            "space" | " " => 2050,
            "up" | "arrowup" => 2012,
            "down" | "arrowdown" => 2013,
            "left" | "arrowleft" => 2014,
            "right" | "arrowright" => 2015,
            "pageup" => 2068,
            "pagedown" => 2069,
            "menu" | "contextmenu" => 2067,
            "home" => 2081,
            "end" => 2082,
            "comma" | "," => 2043,
            "period" | "." => 2044,
            "grave" | "`" => 2056,
            "minus" | "-" => 2057,
            "equal" | "equals" | "=" => 2058,
            "bracketleft" | "[" => 2059,
            "bracketright" | "]" => 2060,
            "backslash" | "\\" => 2061,
            "semicolon" | ";" => 2062,
            "quote" | "'" => 2063,
            "slash" | "/" => 2064,
            "numlock" => 2102,
            "numpad0" => 2103,
            "numpad1" => 2104,
            "numpad2" => 2105,
            "numpad3" => 2106,
            "numpad4" => 2107,
            "numpad5" => 2108,
            "numpad6" => 2109,
            "numpad7" => 2110,
            "numpad8" => 2111,
            "numpad9" => 2112,
            "numpaddivide" => 2113,
            "numpadmultiply" | "*" => 2114,
            "numpadsubtract" => 2115,
            "numpadadd" => 2116,
            "numpaddecimal" => 2117,
            "numpadcomma" => 2118,
            "numpadenter" => 2119,
            "numpadequal" => 2120,
            "f1" => 2090,
            "f2" => 2091,
            "f3" => 2092,
            "f4" => 2093,
            "f5" => 2094,
            "f6" => 2095,
            "f7" => 2096,
            "f8" => 2097,
            "f9" => 2098,
            "f10" => 2099,
            "f11" => 2100,
            "f12" => 2101,
            text if text.len() == 1 && text.as_bytes()[0].is_ascii_digit() => {
                2000 + (text.as_bytes()[0] - b'0') as u32
            }
            text if text.len() == 1 && text.as_bytes()[0].is_ascii_lowercase() => {
                2017 + (text.as_bytes()[0] - b'a') as u32
            }
            _ => return Err(format!("ERR_NSH_TEST_UNSUPPORTED: hardware key {part:?}")),
        };
        result.push(code);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_hardware_keys_are_reported() {
        assert_eq!(key_codes("mod+a").unwrap(), [2072, 2017]);
        assert_eq!(key_codes("Enter").unwrap(), [2054]);
        assert_eq!(key_codes("pageup").unwrap(), [2068]);
        assert_eq!(key_codes("pagedown").unwrap(), [2069]);
        assert_eq!(key_codes("menu").unwrap(), [2067]);
        assert_eq!(key_codes("0").unwrap(), [2000]);
        assert_eq!(key_codes("9").unwrap(), [2009]);
        assert_eq!(key_codes("f1").unwrap(), [2090]);
        assert_eq!(key_codes("f12").unwrap(), [2101]);
        assert_eq!(key_codes(".").unwrap(), [2044]);
        assert_eq!(key_codes("-").unwrap(), [2057]);
        assert!(key_codes("unknown").is_err());
    }
    #[test]
    fn numpad_codes_match_ohos_sdk() {
        let digits = [
            "numlock", "numpad0", "numpad1", "numpad2", "numpad3", "numpad4", "numpad5", "numpad6",
            "numpad7", "numpad8", "numpad9",
        ];
        assert_eq!(
            digits.map(|k| key_codes(k).unwrap()[0]),
            [
                2102, 2103, 2104, 2105, 2106, 2107, 2108, 2109, 2110, 2111, 2112
            ]
        );
        let keys = [
            "numpaddivide",
            "numpadmultiply",
            "numpadsubtract",
            "numpadadd",
            "numpaddecimal",
            "numpadcomma",
            "numpadenter",
            "numpadequal",
        ];
        assert_eq!(
            keys.map(|k| key_codes(k).unwrap()[0]),
            [2113, 2114, 2115, 2116, 2117, 2118, 2119, 2120]
        );
    }

    #[test]
    fn stationary_hold_sends_only_down_until_the_agent_drops() {
        let at = Point::new(Points(30.0), Points(40.0));
        let actions = std::cell::RefCell::new(Vec::new());
        let options = nsh_testing::DragOptions::default().hold(std::time::Duration::ZERO);
        drag_and_hold(at, at, options, |action, position| {
            assert_eq!(position, at);
            actions.borrow_mut().push(action);
            Ok(())
        })
        .unwrap();
        assert!(matches!(actions.into_inner().as_slice(), [Touch::Down]));
    }
}
