//! Global keys through a passive X11 grab, so both press and release arrive.

use std::sync::mpsc::Sender;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
use x11rb::protocol::Event;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Command,
    Dictate,
    Cancel,
}

/// `(key, is_pressed)`
pub type KeyEvent = (Key, bool);

fn keysym(name: &str) -> Option<u32> {
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=12).contains(&n).then(|| 0xffbd + n);
    }
    match name {
        "Pause" => Some(0xff13),
        "Scroll_Lock" => Some(0xff14),
        "Menu" => Some(0xff67),
        "Control_R" => Some(0xffe4),
        "Alt_R" => Some(0xffea),
        _ => None,
    }
}

/// Grabs the three keys and sends their presses and releases. The names come
/// from `ZERO_KEY_COMMAND`, `ZERO_KEY_DICTATE` and `ZERO_KEY_CANCEL`.
pub fn listen<T: Send + 'static>(
    events: Sender<T>,
    wrap: fn(KeyEvent) -> T,
) -> Result<String, String> {
    let fail = |e: &dyn std::fmt::Display| format!("X11: {e}");
    let (connection, screen) = x11rb::connect(None).map_err(|e| fail(&e))?;
    let setup = connection.setup();
    let root = setup.roots[screen].root;
    let (low, high) = (setup.min_keycode, setup.max_keycode);
    let map = connection
        .get_keyboard_mapping(low, high - low + 1)
        .map_err(|e| fail(&e))?
        .reply()
        .map_err(|e| fail(&e))?;
    let per_code = usize::from(map.keysyms_per_keycode);

    let mut grabbed = Vec::new();
    let mut described = Vec::new();
    for (key, variable, default) in [
        (Key::Command, "ZERO_KEY_COMMAND", "F8"),
        (Key::Dictate, "ZERO_KEY_DICTATE", "F9"),
        (Key::Cancel, "ZERO_KEY_CANCEL", "F10"),
    ] {
        let name = std::env::var(variable).unwrap_or_else(|_| default.into());
        let wanted = keysym(&name).ok_or_else(|| format!("{variable}: unknown key {name}"))?;
        let code = map
            .keysyms
            .chunks(per_code)
            .position(|symbols| symbols.first() == Some(&wanted))
            .map(|i| low + i as u8)
            .ok_or_else(|| format!("this keyboard has no {name} key"))?;
        // Also with Caps Lock and Num Lock on.
        let locks = [0, u16::from(ModMask::LOCK), u16::from(ModMask::M2)];
        for modifiers in [locks[0], locks[1], locks[2], locks[1] | locks[2]] {
            connection
                .grab_key(
                    false,
                    root,
                    ModMask::from(modifiers),
                    code,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map_err(|e| fail(&e))?
                .check()
                .map_err(|_| {
                    format!("{name} is already taken by another program; set {variable}")
                })?;
        }
        grabbed.push((code, key));
        described.push(format!("{name} = {key:?}"));
    }

    std::thread::spawn(move || {
        let find = |code: u8| grabbed.iter().find(|g| g.0 == code).map(|g| g.1);
        let mut waiting = None;
        loop {
            let event = match waiting.take() {
                Some(event) => event,
                None => match connection.wait_for_event() {
                    Ok(event) => event,
                    Err(_) => return,
                },
            };
            let sent = match event {
                Event::KeyPress(e) => find(e.detail).map(|k| events.send(wrap((k, true)))),
                Event::KeyRelease(e) => {
                    // A held key repeats as release + press with one timestamp.
                    std::thread::sleep(Duration::from_millis(5));
                    match connection.poll_for_event() {
                        Ok(Some(Event::KeyPress(next)))
                            if next.detail == e.detail && next.time == e.time =>
                        {
                            continue;
                        }
                        Ok(next) => waiting = next,
                        Err(_) => return,
                    }
                    find(e.detail).map(|k| events.send(wrap((k, false))))
                }
                _ => None,
            };
            if matches!(sent, Some(Err(_))) {
                return;
            }
        }
    });
    Ok(described.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names() {
        assert_eq!(keysym("F1"), Some(0xffbe));
        assert_eq!(keysym("F12"), Some(0xffc9));
        assert_eq!(keysym("F13"), None);
        assert_eq!(keysym("a"), None);
    }
}
