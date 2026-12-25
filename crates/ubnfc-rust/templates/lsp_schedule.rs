//! 変更が続くあいだ解析を待つ stdio のループ（#280）。決まりは Java の `JsonRpc` と同じ。
//!
//! - `didChange` は本文だけを差し替え、変更が止まってから待ち時間が過ぎたら、最後の版だけを解析して診断を送る。
//! - 診断を送る直前に、その文書の新しい変更か閉じる通知がもう届いていれば、古い診断なので送らない。
//! - 要求は待たせない。その時点の最新の本文で答える。
//!
//! 読み取りだけを別のスレッドで行い、処理は呼び出したスレッドで届いた順に行う。
use super::Json;
use std::collections::{BTreeMap, VecDeque};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// 変更が止まってから解析するまでの待ち時間の既定。続けて打つときの打鍵の間隔（およそ 100〜200 ms）より長く、
/// 手を止めてから待たされたと感じにくい長さ。
pub const DEFAULT_DIAGNOSTICS_DELAY: Duration = Duration::from_millis(250);

const DID_CHANGE: &str = "textDocument/didChange";

pub(super) trait Service {
    /// 1 通をすぐに処理する。
    fn handle(&mut self, request: &Json) -> Vec<Json>;
    /// `didChange` の本文だけを受け取り、解析は `settle` まで待つ。
    fn change(&mut self, params: &Json);
    /// 変更が止まった文書を解析し、診断を返す。
    fn settle(&mut self, uri: &str) -> Vec<Json>;
    /// `exit` を受けた後の終了値。
    fn exit_code(&self) -> Option<i32>;
    /// 入力が終わったときの終了値。
    fn end_code(&self) -> i32;
}

/// 変更ごとにすぐ解析して送るループ（待たない）。
pub(super) fn immediate(
    service: &mut impl Service,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<i32> {
    while let Some(request) = super::read_message(&mut input)? {
        for message in service.handle(&request) {
            super::write_frame(&mut output, &message)?;
        }
        if let Some(code) = service.exit_code() {
            return Ok(code);
        }
    }
    Ok(service.end_code())
}

type Frame = io::Result<Json>;

fn method(message: &Json) -> &str {
    message
        .get("method")
        .and_then(|m| m.string().ok())
        .unwrap_or("")
}
fn uri(params: Option<&Json>) -> Option<&str> {
    params?.get("textDocument")?.get("uri")?.string().ok()
}
/// その文書の次の版か、閉じる通知がもう届いているか。
fn superseded(inbox: &VecDeque<Frame>, target: &str) -> bool {
    inbox.iter().flatten().any(|message| {
        matches!(method(message), DID_CHANGE | "textDocument/didClose")
            && uri(message.get("params")) == Some(target)
    })
}
/// 古くなった診断を除いて送る。
fn write(
    output: &mut impl Write,
    inbox: &mut VecDeque<Frame>,
    frames: &Receiver<Frame>,
    messages: Vec<Json>,
) -> io::Result<()> {
    inbox.extend(frames.try_iter());
    for message in messages {
        let published = (method(&message) == "textDocument/publishDiagnostics")
            .then(|| message.get("params")?.get("uri")?.string().ok())
            .flatten();
        if published.is_some_and(|uri| superseded(inbox, uri)) {
            continue;
        }
        super::write_frame(output, &message)?;
    }
    Ok(())
}

pub(super) fn debounced(
    service: &mut impl Service,
    mut input: impl BufRead + Send + 'static,
    mut output: impl Write,
    delay: Duration,
) -> io::Result<i32> {
    let (sender, frames) = mpsc::channel::<Frame>();
    std::thread::spawn(move || loop {
        let (frame, last) = match super::read_message(&mut input) {
            Ok(Some(message)) => (Ok(message), false),
            Ok(None) => return,
            Err(error) => (Err(error), true),
        };
        if sender.send(frame).is_err() || last {
            return;
        }
    });
    let mut inbox = VecDeque::new();
    // 解析を待っている文書 → 待ち終わる時刻。
    let mut pending: BTreeMap<String, Instant> = BTreeMap::new();
    loop {
        inbox.extend(frames.try_iter());
        let now = Instant::now();
        let due = pending
            .iter()
            .find(|(uri, at)| **at <= now && !superseded(&inbox, uri))
            .map(|(uri, _)| uri.clone());
        if let Some(uri) = due {
            pending.remove(&uri);
            let messages = service.settle(&uri);
            write(&mut output, &mut inbox, &frames, messages)?;
            continue;
        }
        let frame = match (inbox.pop_front(), pending.values().min()) {
            (Some(frame), _) => frame,
            (None, None) => match frames.recv() {
                Ok(frame) => frame,
                Err(_) => return Ok(service.end_code()),
            },
            (None, Some(at)) => match frames.recv_timeout(at.saturating_duration_since(now)) {
                Ok(frame) => frame,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(service.end_code()),
            },
        };
        let request = frame?;
        let (name, params) = (method(&request), request.get("params"));
        if request.get("id").is_none() && name == DID_CHANGE {
            service.change(params.unwrap_or(&Json::Null));
            // 形の壊れた変更でも、これが来たために送らなかった診断があるかもしれないので、今の版の診断を送る。
            if let Some(uri) = uri(params) {
                pending.insert(uri.into(), Instant::now() + delay);
            }
            continue;
        }
        let messages = service.handle(&request);
        write(&mut output, &mut inbox, &frames, messages)?;
        // 今の版の診断を送った（か閉じた）文書は、もう待たない。
        if name.starts_with("workspace/didChange") {
            pending.clear();
        } else if name.starts_with("textDocument/did") {
            if let Some(uri) = uri(params) {
                pending.remove(uri);
            }
        }
        if let Some(code) = service.exit_code() {
            return Ok(code);
        }
    }
}
