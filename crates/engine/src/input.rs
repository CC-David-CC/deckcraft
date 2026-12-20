//! Input shared by the desktop MCP provider and the browser editor.
use crate::{Mods, PointerEvent, PointerKind, Session, ToolKind};
use serde_json::{Value, json};

pub fn pointer_kind(k: &str) -> Option<PointerKind> {
    Some(match k {
        "down" => PointerKind::Down,
        "drag" => PointerKind::Drag,
        "up" => PointerKind::Up,
        "move" => PointerKind::Move,
        "doubleclick" | "dblclick" => PointerKind::DoubleClick,
        "tripleclick" => PointerKind::TripleClick,
        "contextclick" | "rightclick" => PointerKind::ContextClick,
        _ => return None,
    })
}

pub fn mods_from(p: &Value) -> Mods {
    let b = |n: &str| p.get(n).and_then(Value::as_bool).unwrap_or(false);
    Mods { shift: b("shift"), alt: b("alt"), cmd: b("cmd") || b("ctrl") }
}

/// A tool name (`select`, `textBox`, `shape`, `pen`, `highlighter`, `eraser`) to a [`ToolKind`].
pub fn tool_kind(name: &str, preset: Option<&str>) -> Option<ToolKind> {
    Some(match name {
        "select" | "selection" | "arrow" => ToolKind::Select,
        "textBox" | "text" | "textbox" => ToolKind::TextBox,
        "shape" => ToolKind::Shape { preset: preset.unwrap_or("rect").to_string() },
        "pen" => ToolKind::Ink { mode: "pen".into(), color: crate::model::Rgba::BLACK, width: 2.0 },
        "highlighter" => ToolKind::Ink { mode: "highlighter".into(), color: crate::model::Rgba::rgb(255, 230, 0), width: 10.0 },
        "eraser" => ToolKind::Ink { mode: "eraser".into(), color: crate::model::Rgba::BLACK, width: 2.0 },
        other if crate::geom::preset::info(other).is_some() => ToolKind::Shape { preset: other.to_string() },
        other if crate::tools::is_freeform_tool(other) => ToolKind::Shape { preset: other.to_string() },
        _ => return None,
    })
}

pub fn point(p: &Value) -> Option<(f64, f64)> {
    let last = p.get("events")?.as_array()?.last()?;
    Some((last["x"].as_f64()?, last["y"].as_f64()?))
}

pub fn dispatch(s: &mut Session, method: &str, p: &Value) -> Result<Value, String> {
    let error = |e: crate::EngineError| e.to_string();
    match method {
        "ui.tool.select" => {
            let name = p["tool"].as_str().ok_or("Choose a tool.")?;
            s.set_tool(tool_kind(name, p["preset"].as_str()).ok_or("Unknown tool.")?);
            Ok(json!({"tool":name}))
        }
        "engine.key" => {
            let mods = mods_from(&p["mods"]);
            if mods.cmd || mods.alt {
                return Err("Use a registered edit command for shortcuts.".into());
            }
            s.key(p["key"].as_str().ok_or("Missing key.")?, mods).map_err(error)
        }
        "engine.text" => {
            let doc = s.doc().map_err(error)?;
            if doc.selection.text.is_none()
                && (doc.selection.shapes.len() != 1 || doc.selected_shapes().iter().any(|sh| sh.text.as_ref().is_some_and(|t| !t.text().is_empty())))
            {
                return Err("Place the agent caret with select and a range, or use set_text to replace a shape.".into());
            }
            s.type_text(p["text"].as_str().ok_or("Missing text.")?).map_err(error)
        }
        "ui.pointer" => {
            let events = p["events"].as_array().filter(|e| !e.is_empty() && e.len() <= 4096).ok_or("Invalid gesture.")?;
            let mut last = Value::Null;
            let mut pressed = false;
            for e in events {
                let kind = pointer_kind(e["kind"].as_str().unwrap_or_default()).ok_or("Invalid pointer event.")?;
                match kind {
                    PointerKind::Down if !pressed => pressed = true,
                    PointerKind::Up if pressed => pressed = false,
                    PointerKind::Drag if pressed => {}
                    PointerKind::Down | PointerKind::Up | PointerKind::Drag => return Err("Incomplete pointer gesture.".into()),
                    _ => {}
                }
                let x = e["x"].as_f64().ok_or("Missing x.")?;
                let y = e["y"].as_f64().ok_or("Missing y.")?;
                let mods = mods_from(e.get("mods").unwrap_or(&p["mods"]));
                last = s.pointer(PointerEvent { kind, x, y, mods, tol: 3.0, pressure: e["pressure"].as_f64().map(|v| v as f32) }).map_err(error)?;
            }
            if pressed {
                return Err("Incomplete pointer gesture.".into());
            }
            Ok(json!({"result":last,"selection":s.active().map(|d|&d.selection)}))
        }
        "engine.commands" => serde_json::to_value(s.commands()).map_err(|e| e.to_string()),
        "document.inspect" => s.execute(method, p).map_err(error),
        "engine.execute" | "command" | "ui.menu.invoke" => {
            let command = p["command"].as_str().or_else(|| p["id"].as_str()).ok_or("Missing command.")?;
            if command.starts_with("file.") || command.starts_with("host.") || command == "edit.historyMode" {
                return Err("Unavailable in the agent editor.".into());
            }
            s.execute(command, &p["params"]).map_err(error)
        }
        _ => Err("Unsupported editor method.".into()),
    }
}
