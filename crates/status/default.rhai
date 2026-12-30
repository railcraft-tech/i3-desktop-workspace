// Default status line for i3-status-aibar.
// Copy this file to ~/.config/i3-status-aibar/status.rhai to customize it.
//
// render(ctx) returns the blocks of the status line.
// A string is one block. An array item can be a string or a map:
//   #{ text: "...", color: "#FF0000", markup: "pango", name: "ipv6" }
// i3bar draws a separator between blocks.
//
// ctx.agents[]:
//   name, active, detail
//   windows[]: name, used, used_text, reset
// ctx.ipv6, ctx.wireless, ctx.ethernet, ctx.battery
// ctx.disk, ctx.load, ctx.memory, ctx.memory_used, ctx.memory_available, ctx.time
// ctx.ipv6_ok, ctx.wireless_ok, ctx.ethernet_ok
// ctx.load_value, ctx.memory_available_gib

fn short_window(name) {
    if name == "5 hours" {
        "5h"
    } else if name == "week" {
        "1w"
    } else {
        name
    }
}

fn percent_color(used) {
    if used >= 90.0 {
        "#FF0000"
    } else if used >= 70.0 {
        "#FFA500"
    } else {
        "#00FF00"
    }
}

fn colored_percent(window) {
    "<span foreground=\"" + percent_color(window.used) + "\">" + window.used_text + "</span>"
}

fn agent_text(agent) {
    let text = agent.name;
    if agent.windows.len() == 0 {
        text += " no data";
    } else {
        let first = true;
        for window in agent.windows {
            if first {
                text += " ";
                first = false;
            } else {
                text += ", ";
            }
            text += short_window(window.name) + "(" + colored_percent(window) + ")";
        }
    }
    text += " " + agent.active.to_string();
    text
}

fn block(text, color) {
    if color == "" {
        #{ text: text }
    } else {
        #{ text: text, color: color }
    }
}

fn up_color(ok) {
    if ok { "#00FF00" } else { "#FF0000" }
}

fn render(ctx) {
    let parts = [];
    for agent in ctx.agents {
        parts.push(#{ text: agent_text(agent), markup: "pango" });
    }
    parts.push(block(ctx.ipv6, up_color(ctx.ipv6_ok)));
    parts.push(block(ctx.wireless, up_color(ctx.wireless_ok)));
    parts.push(block(ctx.ethernet, up_color(ctx.ethernet_ok)));
    parts.push(block(ctx.battery, ""));
    parts.push(block(ctx.disk, ""));
    let load_color = if ctx.load_value > 5.0 { "#FF0000" } else { "" };
    parts.push(block(ctx.load, load_color));
    if ctx.memory_available_gib < 1.0 {
        parts.push(block("MEMORY < " + ctx.memory_available, "#FFFF00"));
    } else {
        parts.push(block(ctx.memory, ""));
    }
    parts.push(block(ctx.time, ""));
    parts
}
