use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

pub(crate) struct Server {
    child: Child,
    pub(crate) display: String,
}

impl Server {
    pub(crate) fn start(screen: &str) -> Option<Server> {
        let spawned = Command::new("Xvfb")
            .args(["-displayfd", "1", "-nolisten", "tcp", "-screen", "0", screen])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(e) => panic!("Xvfb did not start: {e}"),
        };
        let mut line = String::new();
        let out = child.stdout.take().expect("piped stdout");
        BufReader::new(out).read_line(&mut line).expect("the display number");
        let n: u32 = line.trim().parse().expect("a display number");
        Some(Server { child, display: format!(":{n}") })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-TERM", &self.child.id().to_string()]).status();
        let _ = self.child.wait();
    }
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub(crate) enum Seen {
    Key { keycode: u8, down: bool, state: u16 },
    Button { button: u8, down: bool },
    Mapping,
}

pub(crate) struct Client {
    pub(crate) conn: RustConnection,
    root: u32,
}

impl Client {
    pub(crate) fn new(display: &str) -> Client {
        let (conn, num) = RustConnection::connect(Some(display)).expect("client connection");
        let root = conn.setup().roots[num].root;
        let win = conn.generate_id().expect("id");
        let mask = EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            root,
            0,
            0,
            800,
            600,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(mask),
        )
        .expect("window");
        conn.map_window(win).expect("map");
        conn.set_input_focus(InputFocus::POINTER_ROOT, win, 0u32).expect("focus");
        conn.get_input_focus().expect("sync").reply().expect("sync reply");
        Client { conn, root }
    }

    pub(crate) fn seen(&self, want: usize) -> Vec<Seen> {
        self.collect(want, false)
    }

    pub(crate) fn collect(&self, want: usize, mapping: bool) -> Vec<Seen> {
        let mut out = Vec::new();
        let until = Instant::now() + Duration::from_secs(3);
        let mut quiet = Instant::now();
        while Instant::now() < until {
            match self.conn.poll_for_event().expect("event") {
                Some(ev) => {
                    quiet = Instant::now();
                    match ev {
                        Event::KeyPress(e) => {
                            out.push(Seen::Key { keycode: e.detail, down: true, state: u16::from(e.state) })
                        }
                        Event::KeyRelease(e) => {
                            out.push(Seen::Key { keycode: e.detail, down: false, state: u16::from(e.state) })
                        }
                        Event::ButtonPress(e) => out.push(Seen::Button { button: e.detail, down: true }),
                        Event::ButtonRelease(e) => out.push(Seen::Button { button: e.detail, down: false }),
                        Event::MappingNotify(_) if mapping => out.push(Seen::Mapping),
                        _ => {}
                    }
                }
                None => {
                    if out.len() >= want && quiet.elapsed() > Duration::from_millis(150) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        out
    }

    pub(crate) fn keysym(&self, keycode: u8, col: usize) -> u32 {
        let r = self.conn.get_keyboard_mapping(keycode, 1).expect("map").reply().expect("map reply");
        r.keysyms.get(col).copied().unwrap_or(0)
    }

    pub(crate) fn keycode_of(&self, keysym: u32) -> u8 {
        let min = self.conn.setup().min_keycode;
        let max = self.conn.setup().max_keycode;
        let r = self.conn.get_keyboard_mapping(min, max - min + 1).expect("map").reply().expect("map reply");
        let per = usize::from(r.keysyms_per_keycode);
        let at = r.keysyms.chunks(per).position(|row| row[0] == keysym).expect("keysym in the map");
        min + at as u8
    }

    pub(crate) fn pointer(&self) -> (i16, i16) {
        let p = self.conn.query_pointer(self.root).expect("pointer").reply().expect("pointer reply");
        (p.root_x, p.root_y)
    }

    pub(crate) fn expect_keysym(&self, keycode: u8, want: u32) {
        let until = Instant::now() + Duration::from_secs(3);
        while self.keysym(keycode, 0) != want && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(self.keysym(keycode, 0), want);
    }

    pub(crate) fn expect_pointer(&self, want: (i16, i16)) {
        let until = Instant::now() + Duration::from_secs(3);
        while self.pointer() != want && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(self.pointer(), want);
    }

    pub(crate) fn down(&self) -> usize {
        let k = self.conn.query_keymap().expect("keymap").reply().expect("keymap reply");
        k.keys.iter().map(|b| b.count_ones() as usize).sum()
    }
}
