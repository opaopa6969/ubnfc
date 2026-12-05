use super::{integer, Adapter, Json, ToJson, Wire};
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

pub(super) struct RegisteredBreakpoint {
    target: Target,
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

impl Adapter {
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
            return Err("このソースは現在の入力ファイルではありません");
        }
        if text(request, "condition").is_some() {
            return Err("条件付き breakpoint には対応する EvaluatorBridge が必要です");
        }
        let hit_condition = text(request, "hitCondition")
            .map(parse_hit_condition)
            .transpose()?;
        if self.terminated
            || !self
                .steps
                .iter()
                .any(|step| target.matches(self.breakpoint_site(step.span[0])))
        {
            return Err(if target.column.is_none() {
                "この行から始まる AST 節点がありません（文法デバッガは節点の開始行で止まります）"
            } else {
                "この位置から始まる AST 節点がありません"
            });
        }
        if text(request, "logMessage").is_some() {
            return Err("logpoint は未対応です");
        }
        Ok(RegisteredBreakpoint {
            target,
            hit_condition,
            hits: 0,
        })
    }

    pub(super) fn resume(&mut self, wire: &mut Wire<impl Write>) -> io::Result<()> {
        if !self.breakpoints.is_empty() {
            for at in self.cursor.map_or(0, |at| at + 1)..self.steps.len() {
                let site = self.breakpoint_site(self.steps[at].span[0]);
                let mut should_stop = false;
                for breakpoint in &mut self.breakpoints {
                    if breakpoint.target.matches(site) && breakpoint.hit() {
                        should_stop = true;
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

fn parse_hit_condition(value: &str) -> Result<i32, &'static str> {
    const ERROR: &str = "hit condition には 1〜2147483647 の十進整数を指定してください";
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ERROR);
    }
    value
        .parse::<i32>()
        .ok()
        .filter(|&value| value > 0)
        .ok_or(ERROR)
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

fn text<'a>(object: &'a Json, key: &str) -> Option<&'a str> {
    object.get(key)?.string().ok()
}

fn number(value: i32) -> Json {
    Json::Number(value.to_string())
}

fn breakpoint_list(breakpoints: impl Iterator<Item = Json>) -> Json {
    Json::object([("breakpoints", Json::Array(breakpoints.collect()))])
}
