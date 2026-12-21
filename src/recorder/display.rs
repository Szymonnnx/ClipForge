//! One lookup at session start. Never switch monitors on an incidental Alt-Tab.
use std::{env, process::Command};

pub const ACTIVE: &str = "Active display";

fn query(args: &[&str]) -> Option<String> {
    let out = Command::new("timeout").arg("1s").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn sway(node: &serde_json::Value, output: Option<&str>) -> Option<String> {
    let output = if node["type"] == "output" {
        node["name"].as_str()
    } else {
        output
    };
    if node["focused"] == true {
        return output.map(str::to_owned);
    }
    ["nodes", "floating_nodes"].iter().find_map(|k| {
        node[*k]
            .as_array()?
            .iter()
            .find_map(|child| sway(child, output))
    })
}

fn x11() -> Option<String> {
    use x11rb::{
        connection::Connection,
        protocol::{
            randr::ConnectionExt as _,
            xproto::{AtomEnum, ConnectionExt as _},
        },
    };
    let (conn, index) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(index)?.root;
    let active = conn
        .intern_atom(true, b"_NET_ACTIVE_WINDOW")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let window = conn
        .get_property(false, root, active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    let geo = conn.get_geometry(window).ok()?.reply().ok()?;
    let point = conn
        .translate_coordinates(
            window,
            root,
            (geo.width / 2) as i16,
            (geo.height / 2) as i16,
        )
        .ok()?
        .reply()
        .ok()?;
    let x = i32::from(point.dst_x);
    let y = i32::from(point.dst_y);
    let monitor = conn
        .randr_get_monitors(root, true)
        .ok()?
        .reply()
        .ok()?
        .monitors
        .into_iter()
        .find(|m| {
            let dx = x - i32::from(m.x);
            let dy = y - i32::from(m.y);
            (0..i32::from(m.width)).contains(&dx) && (0..i32::from(m.height)).contains(&dy)
        })?;
    String::from_utf8(conn.get_atom_name(monitor.name).ok()?.reply().ok()?.name).ok()
}

pub fn active() -> Option<String> {
    if env::var_os("SWAYSOCK").is_some() {
        let tree = serde_json::from_str(&query(&["swaymsg", "-t", "get_tree", "-r"])?).ok()?;
        return sway(&tree, None);
    }
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        let monitors: Vec<serde_json::Value> =
            serde_json::from_str(&query(&["hyprctl", "monitors", "-j"])?).ok()?;
        return monitors.iter().find(|m| m["focused"] == true)?["name"]
            .as_str()
            .map(str::to_owned);
    }
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        return x11();
    }
    query(&[
        "qdbus6",
        "org.kde.KWin",
        "/KWin",
        "org.kde.KWin.activeOutputName",
    ])
}

#[test]
fn sway_floating_game() {
    let tree = serde_json::json!({"nodes":[{"type":"output","name":"DP-1","nodes":[]},{"type":"output","name":"DP-2","floating_nodes":[{"focused":true}]}]});
    assert_eq!(sway(&tree, None).as_deref(), Some("DP-2"));
}
