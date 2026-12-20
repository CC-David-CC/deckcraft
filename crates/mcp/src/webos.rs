//! The linked editor swaps in a separate selection only during a synchronous
//! native tool call. All presentation edits use the existing shared history.
use crate::{Backend, call_tool, tool_definitions};
use deckcraft_engine::{Selection, Session, clamp_selection};
use serde_json::{Value, json};

/// The browser has one linked document, conditional Files and no OS input.
pub fn catalog() -> Value {
    let mut tools = tool_definitions();
    tools.retain_mut(|t| {
        let name = t["name"].as_str().unwrap_or_default().to_owned();
        let description = match name.as_str() {
            "new_presentation" => "Create and link a new presentation with a title slide.",
            "open_presentation" => "Open and link one exact /workspace PPTX.",
            "save_presentation" => "Save the linked presentation in place, or save a new /workspace PPTX copy. Relink after Save As.",
            "agent_folders" => "Return the WebOS Files workspace.",
            "inspect_document" => "Read the linked presentation, slide order, shared history and agent selection.",
            "inspect_slide" => "Read shapes and speaker notes by zero-based slide index or at the agent cursor.",
            "go_to_slide" => "Move the agent to a zero-based slide index without moving the keyboard cursor.",
            "select" => "Select shapes at the agent cursor without moving the keyboard selection.",
            "list_commands" => "List the linked presentation commands for run_command.",
            "run_command" => "Run slide.notes with slideId and text, edit.undo or edit.redo. Undo and redo include keyboard edits.",
            "screenshot" => "Capture the linked DeckCraft view including its visible UI.",
            "render_slide" => "Render one explicit zero-based slide without moving either cursor.",
            "add_slide" | "set_text" | "add_text_box" | "add_shape" | "insert_chart" | "insert_table" => return true,
            "pointer" => "Use the shared visible slide pointer in slide points. Send a complete down, optional drag and up gesture together.",
            "select_tool" => "Choose a shared visible slide tool. Choose select to finish drawing.",
            "key" => "Send a navigation key to the shared visible slide selection.",
            "type_text" => "Replace text on the single selected shape on the shared visible slide. Use set_text for the private agent cursor.",
            "call_app" => "Read the visible slide and shared selection using ui.inspect.",
            "insert_picture" => "Insert a small inline PNG on the agent slide. Provide base64 data.",
            "batch" => "Read a batch of slide.inspect commands with explicit slide indexes.",
            "export" => "Export one zero-based slide as a new PNG under /workspace.",
            _ => return false,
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
        true
    });
    Value::Array(tools)
}

const COMMANDS: [&str; 3] = ["slide.notes", "edit.undo", "edit.redo"];

#[derive(Default)]
pub struct Writer {
    owner: String,
    doc: u64,
    slide: Option<deckcraft_engine::model::SlideId>,
    selection: Selection,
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
        if owner.is_empty()
            || !matches!(
                name,
                "inspect_document"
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
        let doc = s.active_mut().ok_or("Presentation closed.")?;
        if self.owner != owner || self.doc != doc.uid {
            *self = Self { owner: owner.to_owned(), doc: doc.uid, ..Default::default() };
            self.selection.slide = doc.selection.slide;
        } else if let Some(index) = self.slide.and_then(|id| doc.doc.slide_index(id)) {
            self.selection.slide = index;
        }
        let keyboard_slide = doc.doc.slides.get(doc.selection.slide).map(|slide| slide.id);
        let keyboard = std::mem::replace(&mut doc.selection, self.selection.clone());
        clamp_selection(doc);
        let mut result = call_tool(&mut Linked(s, name), name, args).to_value();
        let doc = s.active_mut().ok_or("Presentation closed.")?;
        self.selection = std::mem::replace(&mut doc.selection, keyboard);
        self.selection.text = None;
        self.slide = doc.doc.slides.get(self.selection.slide).map(|sl| sl.id);
        if let Some(index) = keyboard_slide.and_then(|id| doc.doc.slide_index(id)) {
            doc.selection.slide = index;
        }
        clamp_selection(doc);
        result["cursor"] = json!({"slide":self.selection.slide,"shapes":self.selection.shapes});
        Ok(result)
    }
}
struct Linked<'a>(&'a mut Session, &'a str);

impl Backend for Linked<'_> {
    fn call(&mut self, method: &str, p: Value) -> Result<Value, String> {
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
    fn each_registered_name_has_a_linked_editor_contract() {
        let native = tool_definitions();
        let browser = catalog();
        let names: Vec<_> = native.iter().map(|t| &t["name"]).collect();
        let linked: Vec<_> = browser.as_array().into_iter().flatten().map(|t| &t["name"]).collect();
        assert_eq!(linked, names, "review and exercise the new tool on the linked editor");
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
