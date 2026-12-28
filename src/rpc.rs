//! Winc Code 插件的 JSON-RPC 通道：Content-Length 分帧、通知、同步请求与待处理队列。
//!
//! 主循环是单线程阻塞式：读一帧、分发。处理事件时如果需要弹窗（showInput/showPick）
//! 或打开文件夹（openFolder），同步等待对应回复；期间到达的其他通知先排入队列，
//! 拿到回复后由主循环按序处理。

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};

pub struct Rpc {
    reader: BufReader<io::Stdin>,
    next_id: i64,
    queued: VecDeque<Value>,
}

#[derive(Debug)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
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
            if frame.get("method").is_some() {
                // 等待回复期间到达的通知，稍后按原顺序处理。
                self.queued.push_back(frame);
                continue;
            }
            let Some(frame_id) = frame.get("id").and_then(Value::as_i64) else {
                continue;
            };
            if frame_id != id {
                continue;
            }
            if let Some(error) = frame.get("error") {
                let code = error.get("code").and_then(Value::as_i64).unwrap_or(-32000);
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed")
                    .to_string();
                return Err(RpcError { code, message });
            }
            return Ok(frame.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// 下一条来自 Winc 的消息（通知或请求）；输入结束时返回 `None`。
    pub fn next_message(&mut self) -> Option<Value> {
        if let Some(message) = self.queued.pop_front() {
            return Some(message);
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
        let body = serde_json::to_vec(message).map_err(io::Error::other)?;
        let stdout = io::stdout();
        let mut out = stdout.lock();
        write!(out, "Content-Length: {}\r\n\r\n", body.len())?;
        out.write_all(&body)?;
        out.flush()
    }

    fn read_frame(&mut self) -> io::Result<Option<Value>> {
        let mut length: Option<usize> = None;
        loop {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line)?;
            if read == 0 {
                return Ok(None);
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                if length.is_some() {
                    break;
                }
                continue;
            }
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
        self.reader.read_exact(&mut body)?;
        let value = serde_json::from_slice(&body)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Ok(Some(value))
    }
}
