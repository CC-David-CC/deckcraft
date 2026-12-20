//! Registry-backed tools use the same independent engine participant on both hosts.
use crate::{Backend, call_tool, tool_definitions};
use deckcraft_engine::Session;
use serde_json::{Value, json};

/// The browser has one linked document, conditional Files and no OS input.
pub fn catalog() -> Value {
    let mut tools = tool_definitions();
    // Discovery comes from the native registry. Only override browser-specific
    // constraints here. Each dispatch still needs a supported editor operation.
    for t in &mut tools {
        let name = t["name"].as_str().unwrap_or_default().to_owned();
        let description = match name.as_str() {
            "new_presentation" => "Create and link a new presentation with a title slide.",
            "open_presentation" => "Open and link one exact /workspace PPTX.",
            "save_presentation" => "Save the linked presentation in place, or save a new /workspace PPTX copy. Relink after Save As.",
            "agent_folders" => "Return the WebOS Files workspace.",
            "inspect_document" => "Read the linked presentation, slide order, applicable history and agent selection.",
            "inspect_slide" => "Read shapes and speaker notes by zero-based slide index or at the agent cursor.",
            "go_to_slide" => "Move the agent to a zero-based slide index without moving the keyboard cursor.",
            "select" => "Select shape ids, optionally with a range of [paragraph, character] anchor and caret pairs or cell [row, column].",
            "list_commands" => "List the linked presentation commands for run_command.",
            "run_command" => {
                "Run slide.notes with slideId and text, edit.undo or edit.redo. Separate history affects the current participant. Shared history follows edit order."
            }
            "screenshot" => "Capture the linked DeckCraft view including its visible UI.",
            "render_slide" => "Render one explicit zero-based slide without moving either cursor.",
            "pointer" => "Use the agent pointer in slide points. Send a complete down, optional drag and up gesture together.",
            "select_tool" => "Choose the agent drawing tool. Choose select to finish drawing.",
            "key" => "Send a navigation key to the agent selection.",
            "type_text" => "Type at the agent caret. Use select with range to position it, or set_text for whole-shape replacement.",
            "call_app" => "Read both selections using ui.inspect.",
            "insert_picture" => "Insert a small inline PNG on the agent slide. Provide base64 data.",
            "batch" => "Read a batch of slide.inspect commands with explicit slide indexes.",
            "export" => "Export one zero-based slide as a new PNG under /workspace.",
            _ => continue,
        };
        t["description"] = json!(description);
        let s = &mut t["inputSchema"];
        match name.as_str() {
            "call_app" => s["properties"]["method"]["enum"] = json!(["ui.inspect"]),
            "export" => {
                s["required"] = json!(["path", "slide"]);
                s["properties"] = json!({
                    "path":{"type":"string","description":"New /workspace PNG"},
                    "slide":{"type":"integer","minimum":0},
                    "format":{"type":"string","enum":["png"]}
                });
            }
            "insert_picture" => {
                s["required"] = json!(["data"]);
                if let Some(properties) = s["properties"].as_object_mut() {
                    properties.remove("path");
                }
            }
            "new_presentation" => s["properties"] = json!({}),
            "render_slide" => {
                s["required"] = json!(["slide"]);
                if let Some(properties) = s["properties"].as_object_mut() {
                    properties.remove("edit");
                }
            }
            "run_command" => s["properties"]["command"]["enum"] = json!(COMMANDS),
            "open_presentation" | "save_presentation" => s["properties"]["path"]["description"] = json!("Exact /workspace path ending in .pptx"),
            _ => {}
        }
    }
    Value::Array(tools)
}

const COMMANDS: [&str; 3] = ["slide.notes", "edit.undo", "edit.redo"];

#[derive(Default)]
pub struct Writer {
    owner: String,
}

impl Writer {
    /// A stale cancellation cannot release the next session.
    pub fn release(&mut self, owner: &str) {
        if self.owner == owner {
            *self = Self::default();
        }
    }

    /// Keep both cursors attached to slide identities across insertions and undo.
    pub fn apply(&mut self, s: &mut Session, owner: &str, name: &str, args: &Value) -> Result<Value, String> {
        self.apply_pending(s, owner, name, args, None)
    }
    pub fn apply_pending(&mut self, s: &mut Session, owner: &str, name: &str, args: &Value, notes: Option<usize>) -> Result<Value, String> {
        if owner.is_empty()
            || !matches!(
                name,
                "undo_human_edit"
                    | "pointer"
                    | "key"
                    | "type_text"
                    | "select_tool"
                    | "inspect_document"
                    | "inspect_slide"
                    | "go_to_slide"
                    | "select"
                    | "list_commands"
                    | "run_command"
                    | "add_slide"
                    | "set_text"
                    | "add_text_box"
                    | "add_shape"
                    | "insert_chart"
                    | "insert_table"
                    | "batch"
                    | "insert_picture"
            )
        {
            return Err("Unsupported linked tool.".into());
        }
        self.owner = owner.to_owned();
        let mut result = s.agent_action(owner, notes, deckcraft_engine::input::point(args), |session| {
            Ok(call_tool(&mut Linked(session, name), name, args).to_value())
        })?;
        if let Some((doc, _)) = s.agent_view() {
            result["cursor"] = serde_json::to_value(&doc.selection).map_err(|e| e.to_string())?;
        }
        Ok(result)
    }
}
struct Linked<'a>(&'a mut Session, &'a str);

impl Backend for Linked<'_> {
    fn call(&mut self, method: &str, p: Value) -> Result<Value, String> {
        if matches!(
            (self.1, method),
            ("pointer", "ui.pointer") | ("key", "engine.key") | ("type_text", "engine.text") | ("select_tool", "ui.tool.select")
        ) {
            return deckcraft_engine::input::dispatch(self.0, method, &p);
        }
        if method == "engine.commands" {
            return Ok(Value::Array(
                self.0
                    .commands()
                    .into_iter()
                    .filter(|c| COMMANDS.contains(&c.id))
                    .map(|c| json!({"id":c.id,"label":c.label,"enabled":c.enabled}))
                    .collect(),
            ));
        }
        let (cmd, args) = if method == "engine.execute" { (p["command"].as_str().unwrap_or_default(), &p["params"]) } else { (method, &p) };
        let allowed = match self.1 {
            "undo_human_edit" => cmd == "edit.undoHuman",
            "run_command" => COMMANDS.contains(&cmd),
            "inspect_document" => cmd == "document.inspect",
            "inspect_slide" => cmd == "slide.inspect",
            "go_to_slide" => cmd == "slide.go",
            "select" => cmd == "edit.select",
            "add_slide" => cmd == "slide.new",
            "set_text" => cmd == "text.set",
            "add_shape" => matches!(cmd, "shape.insert" | "shape.fill" | "shape.line"),
            "add_text_box" => matches!(cmd, "insert.textBox" | "text.exit" | "edit.select" | "format.size" | "format.color" | "format.align"),
            "insert_chart" => cmd == "insert.chart",
            "batch" => cmd == "slide.inspect",
            "insert_picture" => cmd == "insert.picture" && args.get("path").is_none(),
            "insert_table" => cmd == "insert.table",
            _ => false,
        };
        if !allowed || args.get("documentId").is_some() {
            return Err("Unsupported linked command.".into());
        }
        let mut value = self.0.execute(cmd, args).map_err(|e| e.to_string())?;
        if cmd == "document.inspect" {
            value["path"] = Value::Null;
        }
        if cmd == "slide.inspect"
            && let Some(map) = value.as_object_mut()
        {
            map.remove("notesBody");
        }
        Ok(value)
    }
    fn has_ui(&self) -> bool {
        false
    }
    fn describe(&self) -> String {
        "Linked presentation".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_discovery_keeps_native_names_and_targeted_history_schema() {
        let native = tool_definitions();
        let browser = catalog();
        let names: Vec<_> = native.iter().map(|t| &t["name"]).collect();
        let linked: Vec<_> = browser.as_array().into_iter().flatten().map(|t| &t["name"]).collect();
        assert_eq!(linked, names, "review and exercise the new tool on the linked editor");
        let index = names.iter().position(|name| **name == "undo_human_edit").expect("targeted undo tool");
        assert_eq!(native[index], browser[index]);
    }

    #[test]
    fn notes_and_shared_history_do_not_move_the_keyboard_slide() -> Result<(), String> {
        let mut s = Session::with_new();
        let mut agent = Writer::default();
        let before = s.active().ok_or("missing presentation")?.selection.clone();
        let add = agent.apply(&mut s, "owner", "add_slide", &json!({"title":"Remaining orders","body":"3 remain"}))?;
        assert_eq!(add["isError"], false);
        let slide = s.active().ok_or("closed")?.doc.slides[1].id;
        for (command, params, expected) in [
            ("slide.notes", json!({"slideId":slide,"text":"Three remaining"}), "Three remaining"),
            ("edit.undo", json!({}), ""),
            ("edit.redo", json!({}), "Three remaining"),
        ] {
            let result = agent.apply(&mut s, "owner", "run_command", &json!({"command":command,"params":params}))?;
            assert_eq!(result["isError"], false);
            assert_eq!(result["cursor"]["slide"], 1);
            let doc = s.active().ok_or("closed")?;
            assert_eq!(doc.selection, before);
            assert_eq!(doc.doc.slides[1].notes_text(), expected);
        }
        agent.release("stale");
        assert_eq!(agent.apply(&mut s, "owner", "inspect_slide", &json!({}))?["cursor"]["slide"], 1);
        agent.release("owner");
        assert_eq!(agent.apply(&mut s, "next", "inspect_slide", &json!({}))?["cursor"]["slide"], 0);
        Ok(())
    }

    #[test]
    fn a_generic_command_cannot_reach_files_or_switch_documents() -> Result<(), String> {
        let mut session = Session::with_new();
        let mut agent = Writer::default();
        let original = session.active().ok_or("closed")?.uid;
        for cmd in ["host.prepareSave", "file.new", "file.close", "app.quit", "file.open", "edit.select"] {
            let result = agent.apply(&mut session, "owner", "run_command", &json!({"command":cmd,"params":{}}))?;
            assert_eq!(result["isError"], true);
            assert_eq!(session.active().ok_or("closed")?.uid, original);
        }
        Ok(())
    }
}
