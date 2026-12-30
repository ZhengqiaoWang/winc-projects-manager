//! Winc Code 插件的 JSON-RPC 通道：Content-Length 分帧、通知、同步请求与待处理队列。
//!
//! 主循环是单线程阻塞式：读一帧、分发。处理事件时如果需要弹窗（showInput/showPick）
//! 或打开文件夹（openFolder），同步等待对应回复；期间到达的其他通知先排入队列，
//! 拿到回复后由主循环按序处理。

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Write};
use std::time::{Duration, Instant};

/// Winc 对 `winc/showPick` 等弹窗请求的一次性操作授权时限。
/// 排队超过这个时长的快捷键触发已经不可能拿到有效授权，继续处理只会弹出误导性的错误。
const INTERACTION_WINDOW: Duration = Duration::from_secs(5);

pub struct Rpc {
    reader: BufReader<io::Stdin>,
    next_id: i64,
    queued: VecDeque<(Instant, Value)>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// 插件与 Winc 宿主之间的通信通道。
/// 生产实现是标准输入输出上的 `Rpc`；单元测试注入内存实现以覆盖完整事件流。
pub trait Channel {
    fn notify(&mut self, method: &str, params: Value);
    fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError>;
}

impl Channel for Rpc {
    fn notify(&mut self, method: &str, params: Value) {
        Rpc::notify(self, method, params);
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        Rpc::request(self, method, params)
    }
}

impl Rpc {
    pub fn new() -> Self {
        Self {
            reader: BufReader::new(io::stdin()),
            next_id: 0,
            queued: VecDeque::new(),
        }
    }

    /// 发送一条通知（无需回复）。
    pub fn notify(&mut self, method: &str, params: Value) {
        let message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        if let Err(error) = self.write_message(&message) {
            eprintln!("winc-projects-manager: failed to send {method}: {error}");
        }
    }

    /// 发送请求并阻塞等待匹配的回复。
    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.write_message(&message).map_err(|error| RpcError {
            code: -1,
            message: format!("write failed: {error}"),
        })?;
        loop {
            let frame = match self.read_frame() {
                Ok(Some(frame)) => frame,
                Ok(None) => {
                    return Err(RpcError {
                        code: -1,
                        message: "connection closed".to_string(),
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    eprintln!("winc-projects-manager: ignoring unreadable message: {error}");
                    continue;
                }
                Err(error) => {
                    return Err(RpcError {
                        code: -1,
                        message: format!("read failed: {error}"),
                    })
                }
            };
            if let Some(reply) = parse_reply(frame, id, Instant::now(), &mut self.queued) {
                return reply;
            }
        }
    }

    /// 下一条来自 Winc 的消息（通知或请求）；输入结束时返回 `None`。
    pub fn next_message(&mut self) -> Option<Value> {
        while let Some((enqueued, message)) = self.queued.pop_front() {
            if !stale_queued_trigger(enqueued, Instant::now(), &message) {
                return Some(message);
            }
        }
        loop {
            match self.read_frame() {
                Ok(Some(frame)) => {
                    if frame.get("method").is_some() {
                        return Some(frame);
                    }
                }
                Ok(None) => return None,
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    eprintln!("winc-projects-manager: ignoring unreadable message: {error}");
                }
                Err(error) => {
                    eprintln!("winc-projects-manager: failed to read message: {error}");
                    return None;
                }
            }
        }
    }

    fn write_message(&self, message: &Value) -> io::Result<()> {
        let stdout = io::stdout();
        let mut out = stdout.lock();
        write_frame_to(&mut out, message)?;
        out.flush()
    }

    fn read_frame(&mut self) -> io::Result<Option<Value>> {
        read_frame_from(&mut self.reader)
    }
}

/// 把一条 JSON-RPC 消息写入任意输出流（Content-Length 为 UTF-8 字节数）。
fn write_frame_to<W: Write>(out: &mut W, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message).map_err(io::Error::other)?;
    write!(out, "Content-Length: {}\r\n\r\n", body.len())?;
    out.write_all(&body)
}

/// 从任意输入流读取一条 JSON-RPC 消息；输入结束返回 `None`，坏帧返回 `InvalidData`。
fn read_frame_from<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut length: Option<usize> = None;
    let mut saw_header = false;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_header {
                break;
            }
            continue;
        }
        saw_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let length = length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "message has no Content-Length")
    })?;
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let value = serde_json::from_slice(&body)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(Some(value))
}

/// 判断一帧是否是当前请求的回复；通知按原顺序排入队列，无关 id 的回复忽略。
fn parse_reply(
    frame: Value,
    id: i64,
    received: Instant,
    queued: &mut VecDeque<(Instant, Value)>,
) -> Option<Result<Value, RpcError>> {
    if frame.get("method").is_some() {
        queued.push_back((received, frame));
        return None;
    }
    let frame_id = frame.get("id").and_then(Value::as_i64)?;
    if frame_id != id {
        return None;
    }
    if let Some(error) = frame.get("error") {
        let code = error.get("code").and_then(Value::as_i64).unwrap_or(-32000);
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("request failed")
            .to_string();
        return Some(Err(RpcError { code, message }));
    }
    Some(Ok(frame.get("result").cloned().unwrap_or(Value::Null)))
}

/// 排队的「快速切换」触发事件若已超过 Winc 的操作授权窗口，则直接丢弃。
/// 这类事件来自 `winc/action` 或点击状态栏的 `winc/statusClicked`；插件上次弹窗阻塞
/// 期间收到它们时无法立刻响应，等轮到处理时宿主授予的一次性授权通常已经失效，
/// 再发 `winc/showPick` 只会向用户弹出宿主的错误提示。
fn stale_queued_trigger(enqueued: Instant, now: Instant, message: &Value) -> bool {
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return false;
    };
    let quick_switch = match method {
        "winc/action" => {
            message
                .get("params")
                .and_then(|params| params.get("action"))
                .and_then(Value::as_str)
                == Some("quick-switch")
        }
        "winc/statusClicked" => {
            message
                .get("params")
                .and_then(|params| params.get("id"))
                .and_then(Value::as_str)
                == Some(crate::ui::STATUS_ID)
        }
        _ => false,
    };
    quick_switch && now.saturating_duration_since(enqueued) > INTERACTION_WINDOW
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(method: &str, params: Value) -> Vec<u8> {
        let mut out = Vec::new();
        write_frame_to(
            &mut out,
            &json!({"jsonrpc":"2.0","method":method,"params":params}),
        )
        .unwrap();
        out
    }

    #[test]
    fn writes_and_reads_utf8_frames_with_headers() {
        let body = frame("winc/notify", json!({"message": "中文提示"}));
        let text = String::from_utf8(body.clone()).unwrap();
        let expected_len = text.split("\r\n\r\n").nth(1).unwrap().len();
        assert!(text.starts_with(&format!("Content-Length: {expected_len}\r\n\r\n")));
        assert!(expected_len > "中文提示".len());

        let mut input = Vec::new();
        input.extend_from_slice(b"\r\nX-Extra: ignored\r\ncontent-length: ");
        input.extend_from_slice(expected_len.to_string().as_bytes());
        input.extend_from_slice(b"\r\n\r\n");
        input.extend_from_slice(&body[text.find("\r\n\r\n").unwrap() + 4..]);
        let mut reader = Cursor::new(input);
        assert_eq!(
            read_frame_from(&mut reader).unwrap(),
            Some(json!({"jsonrpc":"2.0","method":"winc/notify","params":{"message":"中文提示"}}))
        );
        assert_eq!(read_frame_from(&mut reader).unwrap(), None);
    }

    #[test]
    fn rejects_bad_frames_as_invalid_data() {
        let mut missing = Cursor::new(b"X-Other: 1\r\n\r\n{\"jsonrpc\":\"2.0\"}".as_slice());
        assert_eq!(
            read_frame_from(&mut missing).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut bad_json = Cursor::new(b"Content-Length: 3\r\n\r\n{!!".as_slice());
        assert_eq!(
            read_frame_from(&mut bad_json).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn reply_queues_notifications_and_filters_other_ids() {
        let mut queued = VecDeque::new();
        let now = Instant::now();
        let notice =
            json!({"jsonrpc":"2.0","method":"winc/projectsChanged","params":{"projects":[]}});
        assert_eq!(parse_reply(notice.clone(), 1, now, &mut queued), None);
        assert_eq!(
            parse_reply(
                json!({"jsonrpc":"2.0","id":2,"result":true}),
                1,
                now,
                &mut queued
            ),
            None
        );
        assert_eq!(
            parse_reply(json!({"jsonrpc":"2.0"}), 1, now, &mut queued),
            None
        );
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].1, notice);

        assert_eq!(
            parse_reply(json!({"jsonrpc":"2.0","id":1}), 1, now, &mut queued),
            Some(Ok(Value::Null))
        );
        assert_eq!(
            parse_reply(
                json!({"jsonrpc":"2.0","id":1,"result":{"value":"ok"}}),
                1,
                now,
                &mut queued
            ),
            Some(Ok(json!({"value":"ok"})))
        );
        assert_eq!(
            parse_reply(
                json!({"jsonrpc":"2.0","id":1,"error":{"code":-32006,"message":"ssh"}}),
                1,
                now,
                &mut queued
            ),
            Some(Err(RpcError {
                code: -32006,
                message: "ssh".into()
            }))
        );
        assert_eq!(
            parse_reply(
                json!({"jsonrpc":"2.0","id":1,"error":{}}),
                1,
                now,
                &mut queued
            ),
            Some(Err(RpcError {
                code: -32000,
                message: "request failed".into()
            }))
        );
    }

    #[test]
    fn drops_only_expired_queued_quick_switch_triggers() {
        let now = Instant::now();
        let old = now - INTERACTION_WINDOW - Duration::from_secs(1);
        let fresh = now - Duration::from_secs(1);
        let action = json!({"method":"winc/action","params":{"action":"quick-switch"}});
        let status = json!({"method":"winc/statusClicked","params":{"id": crate::ui::STATUS_ID}});
        let other = json!({"method":"winc/action","params":{"action":"other"}});
        let notice = json!({"method":"winc/projectsChanged","params":{"projects":[]}});

        assert!(stale_queued_trigger(old, now, &action));
        assert!(stale_queued_trigger(old, now, &status));
        assert!(!stale_queued_trigger(fresh, now, &action));
        assert!(!stale_queued_trigger(fresh, now, &status));
        assert!(!stale_queued_trigger(old, now, &other));
        assert!(!stale_queued_trigger(old, now, &notice));
    }
}
