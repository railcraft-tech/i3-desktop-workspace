use anyhow::{anyhow, Result};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;

const SYSTEM_TRAY_REQUEST_DOCK: u32 = 0;

pub fn spawn_tray_icon() -> Result<Receiver<()>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("xembed-tray".into())
        .spawn(move || {
            if let Err(err) = run_tray(tx) {
                eprintln!("tray icon: {err}");
            }
        })?;
    Ok(rx)
}

fn run_tray(tx: mpsc::Sender<()>) -> Result<()> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[screen_num];
    let window = conn.generate_id()?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        screen.root,
        0,
        0,
        24,
        24,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(screen.black_pixel)
            .override_redirect(1)
            .event_mask(
                EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::STRUCTURE_NOTIFY,
            ),
    )?;

    let opcode = conn
        .intern_atom(false, b"_NET_SYSTEM_TRAY_OPCODE")?
        .reply()?
        .atom;
    let xembed_info = conn.intern_atom(false, b"_XEMBED_INFO")?.reply()?.atom;
    conn.change_property32(PropMode::REPLACE, window, xembed_info, xembed_info, &[0, 1])?;
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"ai-tray-agents\0ai-tray-agents\0",
    )?;

    let selection = format!("_NET_SYSTEM_TRAY_S{}", screen_num);
    let selection_atom = conn.intern_atom(false, selection.as_bytes())?.reply()?.atom;
    if tray_manager(&conn, selection_atom)?.is_none() {
        return Err(anyhow!("i3 tray is not available"));
    }
    request_dock(&conn, selection_atom, opcode, window)?;

    let mut mapped = false;
    let mut last_dock = Instant::now();
    loop {
        while let Some(event) = conn.poll_for_event()? {
            match event {
                Event::ReparentNotify(reparent) if reparent.window == window => {
                    if reparent.parent == screen.root {
                        conn.unmap_window(window)?;
                        conn.flush()?;
                        mapped = false;
                    } else {
                        conn.map_window(window)?;
                        conn.flush()?;
                        mapped = true;
                        draw_icon(&conn, window, screen)?;
                    }
                }
                Event::Expose(_) if mapped => draw_icon(&conn, window, screen)?,
                Event::ButtonPress(press) if press.detail == 1 => {
                    let _ = tx.send(());
                }
                _ => {}
            }
        }
        if !mapped && last_dock.elapsed() >= Duration::from_millis(500) {
            if tray_manager(&conn, selection_atom)?.is_some() {
                request_dock(&conn, selection_atom, opcode, window)?;
            }
            last_dock = Instant::now();
        }
        thread::sleep(Duration::from_millis(40));
    }
}

fn tray_manager(conn: &impl Connection, selection_atom: Atom) -> Result<Option<Window>> {
    let owner = conn.get_selection_owner(selection_atom)?.reply()?.owner;
    if owner == x11rb::NONE {
        Ok(None)
    } else {
        Ok(Some(owner))
    }
}

fn request_dock(
    conn: &impl Connection,
    selection_atom: Atom,
    opcode: Atom,
    window: Window,
) -> Result<()> {
    let Some(manager) = tray_manager(conn, selection_atom)? else {
        return Ok(());
    };
    let dock = ClientMessageEvent::new(
        32,
        manager,
        opcode,
        ClientMessageData::from([x11rb::CURRENT_TIME, SYSTEM_TRAY_REQUEST_DOCK, window, 0, 0]),
    );
    conn.send_event(false, manager, EventMask::NO_EVENT, dock)?;
    conn.flush()?;
    Ok(())
}

fn draw_icon(conn: &impl Connection, window: Window, screen: &Screen) -> Result<()> {
    let gc = conn.generate_id()?;
    conn.create_gc(
        gc,
        window,
        &CreateGCAux::new().foreground(screen.white_pixel),
    )?;
    conn.poly_fill_rectangle(
        window,
        gc,
        &[Rectangle {
            x: 4,
            y: 4,
            width: 16,
            height: 16,
        }],
    )?;
    conn.free_gc(gc)?;
    conn.flush()?;
    Ok(())
}
