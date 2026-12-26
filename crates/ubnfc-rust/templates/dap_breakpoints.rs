use super::messages::{self, Locale};
use super::{integer, text, Adapter, EvaluatorBridge, Json, NodeRef, ToJson, Wire};
use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy)]
struct Target {
    line: i32,
    column: Option<i32>,
}

impl Target {
    fn matches(self, (line, column): (i32, i32)) -> bool {
        self.line == line && self.column.is_none_or(|at| at == column)
    }
}

enum LogPart {
    Literal(String),
    Expression(String),
}

pub(super) struct RegisteredBreakpoint {
    target: Target,
    condition: Option<String>,
    log_message: Option<Vec<LogPart>>,
    hit_condition: Option<i32>,
    hits: i32,
}

impl RegisteredBreakpoint {
    fn hit(&mut self) -> bool {
        self.hit_condition.is_none_or(|threshold| {
            self.hits = self.hits.wrapping_add(1);
            self.hits == threshold
        })
    }
}

pub(super) struct BreakpointHits {
    generation: u64,
    counts: Vec<i32>,
}

impl BreakpointHits {
    pub(super) fn capture(generation: u64, breakpoints: &[RegisteredBreakpoint]) -> Self {
        Self {
            generation,
            counts: breakpoints
                .iter()
                .map(|breakpoint| breakpoint.hits)
                .collect(),
        }
    }

    pub(super) fn restore(&self, generation: u64, breakpoints: &mut [RegisteredBreakpoint]) {
        // 別の setBreakpoints で登録された breakpoint は、この停止点に hit を持たない。
        let counts = if self.generation == generation {
            self.counts.as_slice()
        } else {
            &[]
        };
        for (index, breakpoint) in breakpoints.iter_mut().enumerate() {
            breakpoint.hits = counts.get(index).copied().unwrap_or(0);
        }
    }
}

impl<B: EvaluatorBridge> Adapter<B> {
    pub(super) fn breakpoint_locations(&self, args: &Json) -> Json {
        let first_line = integer(args, "line").unwrap_or(0);
        let last_line = integer(args, "endLine").unwrap_or(first_line);
        let first_column = integer(args, "column").unwrap_or(self.column_base as i32);
        let last_column = integer(args, "endColumn").unwrap_or(i32::MAX);
        let mut locations = BTreeSet::new();
        if !self.terminated
            && self.matches_source(args)
            && first_line >= self.line_base as i32
            && last_line >= first_line
            && first_column >= self.column_base as i32
            && last_column >= self.column_base as i32
        {
            locations.extend(
                self.steps
                    .iter()
                    .map(|step| self.breakpoint_site(step.span[0]))
                    .filter(|&(line, column)| {
                        (first_line..=last_line).contains(&line)
                            && (line != first_line || column >= first_column)
                            && (line != last_line || column <= last_column)
                    }),
            );
        }
        breakpoint_list(locations.into_iter().map(|(line, column)| {
            Json::object([("line", number(line)), ("column", number(column))])
        }))
    }

    pub(super) fn set_breakpoints(&mut self, args: &Json) -> Json {
        let matches_source = self.matches_source(args);
        if matches_source {
            self.breakpoint_generation = self.breakpoint_generation.wrapping_add(1);
            self.breakpoints.clear();
        }
        let requests = match args.get("breakpoints") {
            Some(Json::Array(requests)) => requests.as_slice(),
            _ => &[],
        };
        breakpoint_list(requests.iter().map(|request| {
            let target = Target {
                line: integer(request, "line").unwrap_or(0),
                column: integer(request, "column"),
            };
            let registration = self.register(request, target, matches_source);
            let mut fields = vec![
                ("line", number(target.line)),
                ("verified", Json::Bool(registration.is_ok())),
            ];
            if let Some(column) = target.column {
                fields.push(("column", number(column)));
            }
            match registration {
                Ok(breakpoint) => self.breakpoints.push(breakpoint),
                Err(message) => fields.push(("message", message.to_json())),
            }
            Json::object(fields)
        }))
    }

    fn register(
        &self,
        request: &Json,
        target: Target,
        matches_source: bool,
    ) -> Result<RegisteredBreakpoint, &'static str> {
        if !matches_source {
            return Err(messages::DAP_OTHER_SOURCE.text(self.locale));
        }
        let condition = text(request, "condition");
        if condition.is_some() && !self.bridge.supports_conditional_breakpoints() {
            return Err(messages::DAP_CONDITION_NEEDS_BRIDGE.text(self.locale));
        }
        let hit_condition = text(request, "hitCondition")
            .map(|value| parse_hit_condition(value, self.locale))
            .transpose()?;
        if self.terminated
            || !self
                .steps
                .iter()
                .any(|step| target.matches(self.breakpoint_site(step.span[0])))
        {
            return Err(if target.column.is_none() {
                messages::DAP_NO_NODE_ON_LINE.text(self.locale)
            } else {
                messages::DAP_NO_NODE_AT.text(self.locale)
            });
        }
        let log_message = text(request, "logMessage")
            .map(|message| {
                let parts = parse_log_message(message)
                    .ok_or(messages::DAP_LOGPOINT_SYNTAX.text(self.locale))?;
                if parts
                    .iter()
                    .any(|part| matches!(part, LogPart::Expression(_)))
                    && !self.bridge.supports_logpoint_expressions()
                {
                    return Err(messages::DAP_LOGPOINT_NEEDS_BRIDGE.text(self.locale));
                }
                Ok(parts)
            })
            .transpose()?;
        Ok(RegisteredBreakpoint {
            target,
            condition: condition.map(str::to_owned),
            log_message,
            hit_condition,
            hits: 0,
        })
    }

    pub(super) fn resume(&mut self, wire: &mut Wire<impl Write>) -> io::Result<()> {
        if !self.breakpoints.is_empty() {
            let locale = self.locale;
            for at in self.cursor.map_or(0, |at| at + 1)..self.steps.len() {
                let site = self.breakpoint_site(self.steps[at].span[0]);
                let candidate = self.tree.node(self.steps[at].node).unwrap();
                let mut should_stop = false;
                for breakpoint in &mut self.breakpoints {
                    if !breakpoint.target.matches(site) || !breakpoint.hit() {
                        continue;
                    }
                    let condition = breakpoint.condition.as_deref();
                    if let Some(parts) = &breakpoint.log_message {
                        if condition_matches(&self.bridge, condition, candidate, locale, wire)? {
                            emit_logpoint(&self.bridge, parts, candidate, locale, wire)?;
                        }
                    } else if !should_stop {
                        should_stop =
                            condition_matches(&self.bridge, condition, candidate, locale, wire)?;
                    }
                }
                if should_stop {
                    return self.move_to(at, "breakpoint", wire);
                }
            }
        }
        self.terminate(wire)
    }

    fn matches_source(&self, args: &Json) -> bool {
        let Some(path) = args.get("source").and_then(|source| text(source, "path")) else {
            return false;
        };
        if path.trim().is_empty() || self.program.trim().is_empty() || path.contains('\0') {
            return false;
        }
        let Ok(cwd) = std::env::current_dir() else {
            return false;
        };
        normalized(&cwd, path) == normalized(&cwd, &self.program)
    }

    fn breakpoint_site(&self, offset: usize) -> (i32, i32) {
        let (line, column) = self.site(offset);
        (
            i32::try_from(line).unwrap_or(i32::MAX),
            i32::try_from(column).unwrap_or(i32::MAX),
        )
    }
}

fn parse_hit_condition(value: &str, locale: Locale) -> Result<i32, &'static str> {
    let error = messages::DAP_HIT_CONDITION.text(locale);
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(error);
    }
    value
        .parse::<i32>()
        .ok()
        .filter(|&value| value > 0)
        .ok_or(error)
}

fn normalized(cwd: &Path, path: &str) -> PathBuf {
    let absolute = cwd.join(path);
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn number(value: i32) -> Json {
    Json::Number(value.to_string())
}

fn breakpoint_list(breakpoints: impl Iterator<Item = Json>) -> Json {
    Json::object([("breakpoints", Json::Array(breakpoints.collect()))])
}

fn condition_matches(
    bridge: &impl EvaluatorBridge,
    condition: Option<&str>,
    candidate: NodeRef<'_>,
    locale: Locale,
    wire: &mut Wire<impl Write>,
) -> io::Result<bool> {
    let Some(condition) = condition else {
        return Ok(true);
    };
    let message = match bridge.evaluate_condition(condition, candidate) {
        Ok(Some(value)) => return Ok(value),
        Ok(None) => &messages::DAP_CONDITION_UNKNOWN,
        Err(_) => &messages::DAP_CONDITION_FAILED,
    };
    wire.output("stderr", &format!("{}\n", message.text(locale)))?;
    Ok(false)
}

fn emit_logpoint(
    bridge: &impl EvaluatorBridge,
    parts: &[LogPart],
    candidate: NodeRef<'_>,
    locale: Locale,
    wire: &mut Wire<impl Write>,
) -> io::Result<()> {
    let mut message = String::new();
    for part in parts {
        match part {
            LogPart::Literal(text) => message.push_str(text),
            LogPart::Expression(expression) => {
                let failure = match bridge.evaluate_logpoint_expression(expression, candidate) {
                    Ok(Some(value)) => {
                        message.push_str(&value);
                        continue;
                    }
                    Ok(None) => &messages::DAP_LOGPOINT_UNKNOWN,
                    Err(_) => &messages::DAP_LOGPOINT_FAILED,
                };
                return wire.output("stderr", &format!("{}\n", failure.text(locale)));
            }
        }
    }
    message.push('\n');
    wire.output("console", &message)
}

fn parse_log_message(mut rest: &str) -> Option<Vec<LogPart>> {
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let (part, tail) = if let Some(tail) = rest.strip_prefix("{{") {
            (LogPart::Literal("{".into()), tail)
        } else if let Some(tail) = rest.strip_prefix("}}") {
            (LogPart::Literal("}".into()), tail)
        } else if let Some(expression) = rest.strip_prefix('{') {
            let end = expression.find(['{', '}'])?;
            let (expression, close) = expression.split_at(end);
            let tail = close.strip_prefix('}')?;
            let expression = expression.trim_matches(java_whitespace);
            if expression.is_empty() {
                return None;
            }
            (LogPart::Expression(expression.into()), tail)
        } else {
            let end = rest.find(['{', '}']).unwrap_or(rest.len());
            if end == 0 {
                return None;
            }
            let (literal, tail) = rest.split_at(end);
            (LogPart::Literal(literal.into()), tail)
        };
        parts.push(part);
        rest = tail;
    }
    Some(parts)
}

// String.isBlank / String.strip と同じ Unicode 空白。改行しない空白は式に残す。
fn java_whitespace(ch: char) -> bool {
    matches!(ch, '\u{001c}'..='\u{001f}')
        || (ch.is_whitespace() && !matches!(ch, '\u{0085}' | '\u{00a0}' | '\u{2007}' | '\u{202f}'))
}
