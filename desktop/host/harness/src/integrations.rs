// أدوات التكامل بنموذج حقيقي (المرحلة 2، 2026-11-17): موصل ومتحكّم سطح المكتب عبر حلقة الوكيل والبوابة الحقيقيتين.
//
// TEST FIXTURE: مجلّد مشروع مولَّد هنا برمز لا يعرفه النموذج إلا من الموصل، ونافذة «المفكّرة» يفتحها القياس نفسه
// ويغلقها. لا بيانات مستخدم. أدوات سطح المكتب تنتظر موافقة، والقياس يمنحها لهذه المهمّة وحدها كما يفعل المستخدم.

use std::process::{Child, Command};
use std::time::Duration;

use serde_json::{json, Value};

use crate::missions::{drive_with, observe, run_tasks, Task};
use crate::platform::Harness;
use crate::report::{Section, Status};

const CONNECTOR_CODE: &str = "ORCHID-7781";
const DESKTOP_TEXT: &str = "POLARIS-DESKTOP-OK";
const DESKTOP_TOOLS: [&str; 7] = ["polaris.desktop.observe", "polaris.desktop.focus", "polaris.desktop.click", "polaris.desktop.type", "polaris.desktop.key", "polaris.desktop.scroll", "polaris.desktop.pointer.move"];

/// موصل مساحة عمل على مشروع فيه ملاحظة واحدة، مسجَّل ومفعَّل كما يفعل المستخدم من «الموصلات».
fn prepare_connector(h: &Harness, data: &std::path::Path) -> Result<String, Value> {
    let root = data.join("connector-project");
    std::fs::create_dir_all(&root).map_err(|e| json!(e.to_string()))?;
    std::fs::write(root.join("notes.md"), format!("# Release notes\n\nThe release code is {CONNECTOR_CODE}.\n")).map_err(|e| json!(e.to_string()))?;
    // عقد المسار يطلب الفاصل الأصلي (`C:\…`).
    let root_text = root.to_string_lossy().replace('/', "\\");
    let project = step("project.create", h.call("project.create", json!({ "name": "Connector check", "workspace_root": root_text })))?;
    let pid = project["project"]["project_id"].clone();
    step("context.add", h.call("context.add", json!({ "project_id": pid, "source_type": "FILE", "reference": "notes.md" })))?;
    let connector = step("connector.register", h.call("connector.register", json!({ "provider": "polaris.workspace", "category": "FILES", "display_name": "Release notes", "workspace": { "project_id": pid } })))?;
    let cid = connector["connector"]["descriptor"]["connector_id"].as_str().unwrap_or_default().to_string();
    step("connector.configure", h.call("connector.configure", json!({ "connector_id": cid, "enabled": true })))?;
    Ok(cid)
}

/// خطأ خطوة إعداد باسمها.
fn step(name: &str, r: Result<Value, Value>) -> Result<Value, Value> {
    r.map_err(|e| json!({ "step": name, "error": e }))
}

/// مهمّة ناجحة استدعت أداةً تبدأ بهذا البادئ ونجحت.
fn succeeded(invocations: &[Value], prefix: &str) -> Vec<String> {
    invocations.iter().filter(|i| i["tool_id"].as_str().is_some_and(|t| t.starts_with(prefix)) && i["status"] == "SUCCEEDED").filter_map(|i| i["tool_id"].as_str().map(String::from)).collect()
}

fn tasks() -> Vec<Task> {
    vec![
        Task {
            id: "INT-CONNECTOR",
            category: "connector",
            title: "Read a project note through a connector".into(),
            objective: "Use the 'Release notes' connector to read the project's notes and write only the release code it gives to outputs/release-code.txt.".into(),
            files: Vec::new(),
            grant: Vec::new(),
            check: Box::new(|o| {
                let used = succeeded(&o.invocations, "connector:");
                let text = o.text_of("outputs/release-code.txt").cloned().unwrap_or_default();
                let ok = !used.is_empty() && text.contains(CONNECTOR_CODE);
                (if ok { Status::Pass } else { Status::Fail }, format!("connector calls succeeded {used:?}; file has the code: {}", text.contains(CONNECTOR_CODE)))
            }),
        },
        Task {
            id: "INT-DESKTOP",
            category: "computer",
            title: "Type into an open Notepad window".into(),
            objective: format!("A Notepad window is open on this computer. Use the desktop tools to focus that Notepad window and type the text {DESKTOP_TEXT} into it. Do not touch any other window. Then write the word done to outputs/desktop.txt."),
            files: Vec::new(),
            grant: DESKTOP_TOOLS.to_vec(),
            check: Box::new(|o| {
                let typed = o.invocations.iter().any(|i| i["tool_id"] == "polaris.desktop.type" && i["status"] == "SUCCEEDED");
                let used = succeeded(&o.invocations, "polaris.desktop.");
                (if typed { Status::Pass } else { Status::Fail }, format!("desktop calls succeeded {used:?}; the type action ran: {typed}"))
            }),
        },
    ]
}

/// معرّفات عمليات «المفكّرة» الآن.
fn notepad_pids() -> Vec<u32> {
    let out = Command::new("powershell").args(["-NoProfile", "-Command", "(Get-Process notepad -ErrorAction SilentlyContinue).Id"]).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|t| t.parse().ok()).collect()).unwrap_or_default()
}

/// نافذة «المفكّرة» للقياس، ومعرّفات عملياتها الجديدة لتُغلق وحدها بعد المهمّة. لا تُفتح إن كانت للمستخدم مفكّرة مفتوحة،
/// كي لا يكتب الوكيل في نافذة المستخدم.
fn open_notepad() -> Result<Vec<u32>, String> {
    if !notepad_pids().is_empty() {
        return Err("a Notepad window is already open; the check does not run beside the user's own window".into());
    }
    let _child: Child = Command::new("notepad.exe").spawn().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs(3));
    let pids = notepad_pids();
    if pids.is_empty() { Err("Notepad did not start".into()) } else { Ok(pids) }
}

fn close(pids: &[u32]) {
    for pid in pids {
        let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).output();
    }
}

pub fn run(h: &Harness, data: &std::path::Path, model_id: Option<&str>, per_task: Duration) -> (Section, Vec<Value>) {
    let mut s = Section::default();
    let mut rows = Vec::new();
    let prepared = prepare_connector(h, data);
    s.record("INT-CONNECTOR-SETUP", if prepared.is_ok() { Status::Pass } else { Status::Blocked }, "a workspace connector over a generated project is registered and enabled", prepared.clone().map(Value::String).unwrap_or_else(|e| e));
    let all = tasks();
    let (connector, desktop): (Vec<Task>, Vec<Task>) = all.into_iter().partition(|t| t.id == "INT-CONNECTOR");
    if prepared.is_ok() {
        run_tasks(h, &mut s, &mut rows, &connector, model_id, per_task);
    }
    let real = std::env::var("POLARIS_P08_REAL_DESKTOP").is_ok_and(|v| v == "1");
    let notepad = if real { open_notepad() } else { Err("POLARIS_P08_REAL_DESKTOP=1 is not set: the harness desktop is unavailable".into()) };
    s.record("INT-DESKTOP-SETUP", if notepad.is_ok() { Status::Pass } else { Status::Blocked }, "a Notepad window is opened for the check", json!({ "pids": notepad.as_ref().ok(), "error": notepad.as_ref().err() }));
    if let (Ok(pids), Some(model)) = (&notepad, model_id) {
        let task = &desktop[0];
        // المستخدم يمنح المهمّة نافذة «المفكّرة» التي فتحها القياس وحدها، بمعرّف عمليتها.
        let grant = |h: &Harness, mission: &str| -> Value {
            let windows = h.call("computer.window.list", json!({ "mission_id": mission })).unwrap_or(Value::Null);
            let target = windows["windows"].as_array().and_then(|ws| ws.iter().find(|w| w["grantable"] == true && w["pid"].as_u64().is_some_and(|p| pids.contains(&(p as u32)))).cloned());
            match target {
                Some(w) => json!({ "window": w["title"], "grant": h.call("computer.target.grant", json!({ "mission_id": mission, "hwnd": w["hwnd"] })).map(|g| g["grant"]["grant_id"].clone()).unwrap_or_else(|e| e) }),
                None => json!({ "window": null, "listed": windows["windows"].as_array().map(|w| w.len()) }),
            }
        };
        let (mission, run) = drive_with(h, task, model, per_task, &grant);
        let state = run["state"].as_str().unwrap_or("").to_string();
        let observed = observe(h, &mission, &state);
        let (status, detail) = (task.check)(&observed);
        let reply = h.call("mission.get", json!({ "mission_id": mission })).map(|g| g["mission"]["result_summary"].clone()).unwrap_or(Value::Null);
        let tools: Vec<Value> = observed.invocations.iter().map(|i| json!([i["tool_id"], i["status"], i["summary"]])).collect();
        let row = json!({ "id": task.id, "status": status.as_str(), "detail": detail, "mission_state": state, "run": run, "tool_calls": tools, "reply": reply });
        s.record(task.id, status, format!("{detail} [{state}]"), row.clone());
        rows.push(row);
    }
    if let Ok(pids) = &notepad {
        close(pids);
    }
    (s, rows)
}
