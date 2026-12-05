use std::any::Any;
use ubnfc_generated::ast::tree::{Node, NodeRef};
use ubnfc_generated::dap::{
    self, Evaluation, EvaluationError, EvaluatorBridge, EvaluatorSnapshot, NamedValue,
};

#[derive(Clone, Default)]
struct Stage5Bridge {
    total: i32,
    conditional: bool,
    reversible: bool,
    visits: usize,
    reject_restore: bool,
    skip_snapshot: bool,
}

fn sum(node: NodeRef<'_>) -> i32 {
    match node.get() {
        Node::g_Stage5AST_2e_Program(program) => program.g_items().iter().map(sum).sum(),
        Node::g_Stage5AST_2e_Block(block) => block.g_items().iter().map(sum).sum(),
        Node::g_Stage5AST_2e_Let(value) => value.g_value().parse().unwrap(),
        _ => 0,
    }
}

impl Stage5Bridge {
    fn detail(&self) -> NamedValue {
        NamedValue {
            name: "total".into(),
            value: self.total.to_string(),
            type_name: Some("number".into()),
            children: Vec::new(),
        }
    }

    fn read(&self, expression: &str) -> Option<Evaluation> {
        let (result, ty, children) = match expression {
            "total" => (self.total.to_string(), "number", Vec::new()),
            "visits" if self.reversible => (self.visits.to_string(), "number", Vec::new()),
            "details" => ("state".into(), "object", vec![self.detail()]),
            "long" => (format!("{}😀", "x".repeat(199)), "text", Vec::new()),
            _ => return None,
        };
        Some(Evaluation {
            result,
            type_name: Some(ty.into()),
            children,
        })
    }
}

impl EvaluatorBridge for Stage5Bridge {
    fn on_launch(&mut self, _: &str, _: &str, root: NodeRef<'_>) {
        self.total = if self.reversible { 0 } else { sum(root) };
        self.visits = 0;
        self.reject_restore = false;
        self.skip_snapshot = false;
    }

    fn on_enter_node(&mut self, node: NodeRef<'_>) {
        if self.reversible {
            if let Node::g_Stage5AST_2e_Let(value) = node.get() {
                self.total += value.g_value().parse::<i32>().unwrap();
                self.visits += 1;
            }
        }
    }

    fn variables(&self, _: NodeRef<'_>) -> Vec<NamedValue> {
        vec![NamedValue {
            name: "evaluator".into(),
            value: "state".into(),
            type_name: Some("object".into()),
            children: vec![self.detail()],
        }]
    }

    fn evaluate(
        &mut self,
        expression: &str,
        _: Option<NodeRef<'_>>,
        context: Option<&str>,
    ) -> Option<Evaluation> {
        if self.reversible && context == Some("repl") {
            match expression {
                "reject-restore" | "throw-restore" => self.reject_restore = true,
                "ready" => self.reject_restore = false,
                "skip-snapshot" => self.skip_snapshot = true,
                _ => return self.read(expression),
            }
            return Some(Evaluation {
                result: "ok".into(),
                type_name: Some("text".into()),
                children: Vec::new(),
            });
        }
        self.read(expression)
    }

    fn watch(&self, expression: &str, _: NodeRef<'_>) -> Option<Evaluation> {
        self.read(expression)
    }

    fn supports_conditional_breakpoints(&self) -> bool {
        self.conditional
    }

    fn evaluate_condition(
        &self,
        expression: &str,
        candidate: NodeRef<'_>,
    ) -> Result<Option<bool>, EvaluationError> {
        match expression {
            "true" => Ok(Some(true)),
            "false" => Ok(Some(false)),
            "only-b" => match candidate.get() {
                Node::g_Stage5AST_2e_Let(value) if value.g_name() == "b" => Ok(Some(true)),
                _ => Err(EvaluationError),
            },
            "failure" => Err(EvaluationError),
            _ => Ok(None),
        }
    }

    fn supports_logpoint_expressions(&self) -> bool {
        self.conditional
    }

    fn evaluate_logpoint_expression(
        &self,
        expression: &str,
        _: NodeRef<'_>,
    ) -> Result<Option<String>, EvaluationError> {
        if expression == "failure" {
            return Err(EvaluationError);
        }
        Ok(self.read(expression).map(|value| value.result))
    }

    fn supports_reverse_execution(&self) -> bool {
        self.reversible
    }

    fn snapshot(&self) -> Option<EvaluatorSnapshot> {
        if self.skip_snapshot {
            return None;
        }
        Some(Box::new((self.total, self.visits)))
    }

    fn restored(&self, snapshot: &dyn Any) -> Result<Self, EvaluationError> {
        if self.reject_restore {
            return Err(EvaluationError);
        }
        let &(total, visits) = snapshot
            .downcast_ref::<(i32, usize)>()
            .ok_or(EvaluationError)?;
        Ok(Self {
            total,
            visits,
            ..self.clone()
        })
    }

    fn set_variable(
        &mut self,
        reference: Option<i32>,
        name: Option<&str>,
        value: Option<&str>,
        node: Option<NodeRef<'_>>,
    ) -> Option<Evaluation> {
        if node.is_none() || name != Some("total") || reference != Some(1) {
            return None;
        }
        self.total = value?.parse().ok()?;
        self.read("total")
    }
}

fn main() -> std::io::Result<()> {
    let mode = std::env::args().nth(1);
    dap::serve_with_bridge(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        Stage5Bridge {
            conditional: mode.as_deref() == Some("Stage5Bridge$Conditional"),
            reversible: mode.as_deref() == Some("Stage5Bridge$Reversible"),
            ..Stage5Bridge::default()
        },
    )
}
