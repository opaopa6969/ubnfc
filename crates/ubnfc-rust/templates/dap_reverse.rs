use super::breakpoints::BreakpointHits;
use super::messages;
use super::{Adapter, EvaluatorBridge, EvaluatorSnapshot, Reply, Wire};
use std::io::{self, Write};

pub(super) struct StopSnapshot {
    cursor: usize,
    reason: &'static str,
    evaluator: EvaluatorSnapshot,
    hits: BreakpointHits,
}

impl<B: EvaluatorBridge> Adapter<B> {
    pub(super) fn record_stop(&mut self, cursor: usize, reason: &'static str) {
        if !self.bridge.supports_reverse_execution() {
            return;
        }
        let Some(evaluator) = self.bridge.snapshot() else {
            self.stop_history.clear();
            return;
        };
        self.stop_history.push(StopSnapshot {
            cursor,
            reason,
            evaluator,
            hits: BreakpointHits::capture(self.breakpoint_generation, &self.breakpoints),
        });
    }

    pub(super) fn move_back(
        &mut self,
        request: &str,
        wire: &mut Wire<impl Write>,
    ) -> io::Result<Reply> {
        if !self.bridge.supports_reverse_execution() {
            return Ok(Err(
                messages::DAP_REVERSE_UNSUPPORTED.format(self.locale, &[request])
            ));
        }
        let Some(mut target) = self.stop_history.len().checked_sub(2) else {
            return Ok(Err(messages::DAP_NO_EARLIER_STOP.text(self.locale).into()));
        };
        let reverse_continue = request == "reverseContinue";
        if reverse_continue {
            while target > 0 && self.stop_history[target].reason != "breakpoint" {
                target -= 1;
            }
        }
        let snapshot = &self.stop_history[target];
        let Ok(replacement) = self.bridge.restored(snapshot.evaluator.as_ref()) else {
            return Ok(Err(messages::DAP_RESTORE_FAILED.text(self.locale).into()));
        };

        let reason = if reverse_continue {
            snapshot.reason
        } else {
            "step"
        };
        self.bridge = replacement;
        self.cursor = Some(snapshot.cursor);
        snapshot
            .hits
            .restore(self.breakpoint_generation, &mut self.breakpoints);
        self.stop_history.truncate(target + 1);
        self.stop(reason, wire)?;
        Ok(Ok(None))
    }
}
