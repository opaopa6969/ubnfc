//! 型付き AST を前順にたどる stdio Debug Adapter Protocol サーバ。
use super::ast::tree::NodeRef;
use super::editor_json::{Json, ToJson};
use super::editor_support::Positions;
use super::messages::{self, Locale};
use super::protocol_stdio::{read_frame, write_frame};
use super::{AstTree, Decl, ParseOptions, Span};
#[path = "dap_breakpoints.rs"]
mod breakpoints;
use breakpoints::RegisteredBreakpoint;
#[path = "dap_reverse.rs"]
mod reverse;
use reverse::StopSnapshot;
#[path = "dap_variables.rs"]
mod variables;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use variables::Handle;
pub use variables::{Evaluation, EvaluationError, EvaluatorBridge, EvaluatorSnapshot, NamedValue};

const THREAD_ID: usize = 1;

struct Step {
    node: u32,
    span: Span,
    depth: usize,
    parent: Option<usize>,
}

fn steps(root: NodeRef<'_>) -> Vec<Step> {
    let mut walk = vec![(root, 0, None)];
    let mut steps = Vec::<Step>::new();
    while let Some((node, depth, parent)) = walk.pop() {
        let index = steps.len();
        steps.push(Step {
            node: node.id(),
            span: node.span().unwrap_or([0, 0]),
            depth,
            parent,
        });
        let children = walk.len();
        node.for_each_child(|child| {
            if is_ast_child(child.type_id()) {
                walk.push((child, depth + 1, Some(index)));
            }
        });
        walk[children..].reverse();
    }
    for index in (0..steps.len()).rev() {
        if let Some(parent) = steps[index].parent {
            let [start, end] = steps[index].span;
            steps[parent].span[0] = steps[parent].span[0].min(start);
            steps[parent].span[1] = steps[parent].span[1].max(end);
        }
    }
    steps
}

/// DAP 要求を受け、イベントと応答をプロトコル順に返す。
pub fn serve(input: impl BufRead, output: impl Write) -> io::Result<()> {
    serve_with_bridge(input, output, ())
}

/// 言語固有の評価器を組み込んで同じ stdio adapter を起動する。
pub fn serve_with_bridge(
    mut input: impl BufRead,
    mut output: impl Write,
    bridge: impl EvaluatorBridge,
) -> io::Result<()> {
    let mut adapter = Adapter::new(bridge);
    let mut wire = Wire {
        output: &mut output,
        seq: 1,
    };
    while let Some(request) = read_frame(&mut input)? {
        if text(&request, "type") != Some("request") {
            continue;
        }
        let seq = request
            .get("seq")
            .filter(|value| matches!(value, Json::Number(_)))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "DAP request に seq がありません",
                )
            })?;
        let command = text(&request, "command").ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "DAP request に command がありません",
            )
        })?;
        let args = request.get("arguments").unwrap_or(&Json::Null);
        let reply = adapter.request(command, args, &mut wire)?;
        wire.response(seq, command, reply)?;
        if command == "disconnect" {
            break;
        }
    }
    Ok(())
}

type Reply = Result<Option<Json>, String>;

struct Wire<W> {
    output: W,
    seq: usize,
}

impl<W: Write> Wire<W> {
    fn send(&mut self, fields: impl IntoIterator<Item = (&'static str, Json)>) -> io::Result<()> {
        let message = Json::object(fields.into_iter().chain([("seq", self.seq.to_json())]));
        self.seq += 1;
        write_frame(&mut self.output, &message)
    }

    fn event(&mut self, event: &str, body: Option<Json>) -> io::Result<()> {
        self.send(
            [("type", "event".to_json()), ("event", event.to_json())]
                .into_iter()
                .chain(body.map(|body| ("body", body))),
        )
    }

    fn output(&mut self, category: &str, message: &str) -> io::Result<()> {
        self.event(
            "output",
            Some(Json::object([
                ("category", category.to_json()),
                ("output", message.to_json()),
            ])),
        )
    }

    fn response(&mut self, request_seq: &Json, command: &str, reply: Reply) -> io::Result<()> {
        let fields = [
            ("type", "response".to_json()),
            ("request_seq", request_seq.clone()),
            ("command", command.to_json()),
            ("success", Json::Bool(reply.is_ok())),
        ];
        let extra = match reply {
            Ok(body) => body.map(|body| ("body", body)),
            Err(error) => Some(("message", error.to_json())),
        };
        self.send(fields.into_iter().chain(extra))
    }
}

struct Adapter<B> {
    bridge: B,
    program: String,
    tree: AstTree,
    positions: Positions,
    steps: Vec<Step>,
    breakpoints: Vec<RegisteredBreakpoint>,
    breakpoint_generation: u64,
    stop_history: Vec<StopSnapshot>,
    declarations: Vec<Decl>,
    handles: Vec<Handle>,
    cursor: Option<usize>,
    line_base: usize,
    column_base: usize,
    stop_on_entry: bool,
    terminated: bool,
    /// 利用者に見せる文の言語。`initialize` の `locale` で選ぶ（#297）。
    locale: Locale,
}

impl<B: EvaluatorBridge> Adapter<B> {
    fn new(bridge: B) -> Self {
        Self {
            bridge,
            program: String::new(),
            tree: AstTree::default(),
            positions: Positions::new(""),
            steps: Vec::new(),
            breakpoints: Vec::new(),
            breakpoint_generation: 0,
            stop_history: Vec::new(),
            declarations: Vec::new(),
            handles: Vec::new(),
            cursor: None,
            line_base: 1,
            column_base: 1,
            stop_on_entry: true,
            terminated: false,
            locale: Locale::default(),
        }
    }

    fn request(
        &mut self,
        command: &str,
        args: &Json,
        wire: &mut Wire<impl Write>,
    ) -> io::Result<Reply> {
        let body = match command {
            "initialize" => {
                self.line_base = usize::from(args.get("linesStartAt1") != Some(&Json::Bool(false)));
                self.column_base =
                    usize::from(args.get("columnsStartAt1") != Some(&Json::Bool(false)));
                self.locale = Locale::from_json(args.get("locale"));
                Some(self.capabilities())
            }
            "launch" => {
                self.launch(args, wire)?;
                None
            }
            "configurationDone" => {
                if !self.terminated && !self.steps.is_empty() {
                    if self.stop_on_entry {
                        self.move_to(0, "entry", wire)?;
                    } else {
                        self.resume(wire)?;
                    }
                }
                None
            }
            "breakpointLocations" => Some(self.breakpoint_locations(args)),
            "setBreakpoints" => Some(self.set_breakpoints(args)),
            "continue" => {
                if !self.terminated {
                    self.resume(wire)?;
                }
                Some(Json::object([("allThreadsContinued", Json::Bool(true))]))
            }
            "stepIn" | "next" | "stepOut" => {
                if !self.terminated {
                    let start = self.cursor.map_or(0, |at| at + 1);
                    let target = match command {
                        "stepIn" => (start < self.steps.len()).then_some(start),
                        "next" => {
                            let depth = self.cursor.map_or(usize::MAX, |at| self.steps[at].depth);
                            (start..self.steps.len()).find(|&at| self.steps[at].depth <= depth)
                        }
                        _ => {
                            let depth = self.cursor.map_or(0, |at| self.steps[at].depth);
                            (start..self.steps.len()).find(|&at| self.steps[at].depth < depth)
                        }
                    };
                    if let Some(at) = target {
                        self.move_to(at, "step", wire)?;
                    } else {
                        self.terminate(wire)?;
                    }
                }
                None
            }
            "stepBack" | "reverseContinue" => return self.move_back(command, wire),
            "pause" => {
                if self.cursor.is_some() {
                    self.stop("pause", wire)?;
                }
                None
            }
            "threads" => Some(Json::object([(
                "threads",
                Json::Array(vec![Json::object([
                    ("id", THREAD_ID.to_json()),
                    ("name", format!("{GRAMMAR} parse").to_json()),
                ])]),
            )])),
            "stackTrace" => Some(self.stack_trace(args)),
            "scopes" => Some(self.scopes(args)),
            "variables" => Some(self.variables(args)),
            "evaluate" => return Ok(self.evaluate(args)),
            "setVariable" => return Ok(self.set_variable(args)),
            "setExpression" => {
                return Ok(Err(messages::DAP_SET_EXPRESSION.text(self.locale).into()))
            }
            "disconnect" => None,
            _ => return Ok(Err(format!("Unsupported request: {command}"))),
        };
        Ok(Ok(body))
    }

    fn capabilities(&self) -> Json {
        Json::object([
            ("supportsConfigurationDoneRequest", Json::Bool(true)),
            ("supportsEvaluateForHovers", Json::Bool(false)),
            ("supportsSetVariable", Json::Bool(false)),
            (
                "supportsConditionalBreakpoints",
                Json::Bool(self.bridge.supports_conditional_breakpoints()),
            ),
            ("supportsHitConditionalBreakpoints", Json::Bool(true)),
            ("supportsBreakpointLocationsRequest", Json::Bool(true)),
            ("supportsLogPoints", Json::Bool(true)),
            ("supportsSetExpression", Json::Bool(false)),
            (
                "supportsStepBack",
                Json::Bool(self.bridge.supports_reverse_execution()),
            ),
            ("supportsTerminateRequest", Json::Bool(false)),
            ("exceptionBreakpointFilters", Json::Array(Vec::new())),
        ])
    }

    fn launch(&mut self, args: &Json, wire: &mut Wire<impl Write>) -> io::Result<()> {
        wire.event("initialized", None)?;
        self.terminated = false;
        self.cursor = None;
        self.steps.clear();
        self.breakpoints.clear();
        self.breakpoint_generation = 0;
        self.stop_history.clear();
        self.declarations.clear();
        self.handles.clear();
        self.tree = AstTree::default();
        self.program = args
            .get("program")
            .and_then(|v| v.string().ok())
            .unwrap_or("")
            .into();
        self.stop_on_entry = args.get("stopOnEntry") != Some(&Json::Bool(false));
        if self.program.trim().is_empty() {
            let message = messages::DAP_NO_PROGRAM.text(self.locale);
            wire.output("stderr", &format!("{message}\n"))?;
            return self.terminate(wire);
        }
        let text = match fs::read_to_string(&self.program) {
            Ok(text) => text,
            Err(error) => {
                let class = match error.kind() {
                    io::ErrorKind::NotFound => "NoSuchFileException",
                    io::ErrorKind::PermissionDenied => "AccessDeniedException",
                    io::ErrorKind::InvalidData => "MalformedInputException",
                    _ => "IOException",
                };
                wire.output(
                    "stderr",
                    &format!(
                        "{}\n",
                        messages::DAP_UNREADABLE.format(self.locale, &[&self.program, class])
                    ),
                )?;
                return self.terminate(wire);
            }
        };
        self.positions = Positions::new(&text);
        let parsed = super::parse_with_options(
            &text,
            ParseOptions {
                build_ast: false,
                ast_tree: true,
                ..Default::default()
            },
        );
        if let Some(tree) = parsed
            .tree
            .filter(|tree| parsed.ok && tree.root().is_some())
        {
            let root = tree.root().unwrap();
            self.steps = steps(root);
            self.bridge.on_launch(&self.program, &text, root);
            self.tree = tree;
            self.declarations = parsed.declarations;
            return wire.output(
                "stdout",
                &format!(
                    "Parsed {}: {} AST node step(s)\n",
                    self.program,
                    self.steps.len()
                ),
            );
        }
        let Json::Array(diagnostics) = super::lsp::diagnostics_in(&text, "", self.locale) else {
            unreachable!();
        };
        for diagnostic in diagnostics {
            let start = diagnostic
                .get("range")
                .and_then(|range| range.get("start"))
                .unwrap_or(&Json::Null);
            let line = integer(start, "line").unwrap_or(0) + 1;
            let column = integer(start, "character").unwrap_or(0) + 1;
            let severity = match integer(&diagnostic, "severity") {
                Some(2) => "Warning",
                Some(3) => "Information",
                Some(4) => "Hint",
                _ => "Error",
            };
            let message = diagnostic
                .get("message")
                .and_then(|v| v.string().ok())
                .unwrap_or("");
            wire.output(
                "stderr",
                &format!("{}:{line}:{column}: {severity}: {message}\n", self.program),
            )?;
        }
        self.terminate(wire)
    }

    fn move_to(
        &mut self,
        at: usize,
        reason: &'static str,
        wire: &mut Wire<impl Write>,
    ) -> io::Result<()> {
        if let Some(before) = self.cursor {
            self.bridge
                .on_exit_node(self.tree.node(self.steps[before].node).unwrap());
        }
        self.cursor = Some(at);
        self.bridge
            .on_enter_node(self.tree.node(self.steps[at].node).unwrap());
        self.record_stop(at, reason);
        self.stop(reason, wire)
    }

    fn stop(&mut self, reason: &str, wire: &mut Wire<impl Write>) -> io::Result<()> {
        self.handles.clear();
        wire.event(
            "stopped",
            Some(Json::object([
                ("reason", reason.to_json()),
                ("threadId", THREAD_ID.to_json()),
                ("allThreadsStopped", Json::Bool(true)),
            ])),
        )
    }

    fn terminate(&mut self, wire: &mut Wire<impl Write>) -> io::Result<()> {
        if self.terminated {
            return Ok(());
        }
        self.terminated = true;
        self.cursor = None;
        self.stop_history.clear();
        if !self.program.trim().is_empty() {
            wire.output("stdout", &format!("Completed: {}\n", self.program))?;
        }
        wire.event("terminated", Some(Json::object([] as [(&str, Json); 0])))?;
        wire.event(
            "exited",
            Some(Json::object([("exitCode", 0usize.to_json())])),
        )
    }

    fn source(&self) -> Json {
        let name = Path::new(&self.program)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&self.program);
        Json::object([("path", self.program.to_json()), ("name", name.to_json())])
    }

    fn stack_trace(&self, args: &Json) -> Json {
        let mut frames = Vec::new();
        let mut cursor = self.cursor;
        while let Some(index) = cursor {
            let step = &self.steps[index];
            cursor = step.parent;
            let (line, column) = self.site(step.span[0]);
            let (end_line, end_column) = self.site(step.span[1]);
            let node = self.tree.node(step.node).unwrap();
            frames.push(Json::object([
                ("id", (index + 1).to_json()),
                ("name", node.type_name().to_json()),
                ("source", self.source()),
                ("line", line.to_json()),
                ("column", column.to_json()),
                ("endLine", end_line.to_json()),
                ("endColumn", end_column.to_json()),
            ]));
        }
        let total = frames.len();
        let start = integer(args, "startFrame")
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        let levels = integer(args, "levels")
            .filter(|&n| n > 0)
            .map_or(total, |n| n as usize);
        Json::object([
            (
                "stackFrames",
                Json::Array(frames.into_iter().skip(start).take(levels).collect()),
            ),
            ("totalFrames", total.to_json()),
        ])
    }

    fn site(&self, offset: usize) -> (usize, usize) {
        let (line, column) = self.positions.at(offset);
        (line + self.line_base, column + self.column_base)
    }
}

fn text<'a>(object: &'a Json, key: &str) -> Option<&'a str> {
    object.get(key)?.string().ok()
}

fn integer(object: &Json, key: &str) -> Option<i32> {
    match object.get(key)? {
        Json::Number(n) => n.parse().ok(),
        _ => None,
    }
}
