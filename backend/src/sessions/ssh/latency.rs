//! 连接延迟探测（#328「自动检测连接延迟」）：对已建立的 SSH transport 发 SSH
//! 层 keepalive（全局请求 `want_reply=true`）并计时，得到真实的网络往返时延。
//!
//! 为什么是 SSH 层 ping 而不是 `echo` 命令：
//! - 不开 channel、不碰 PTY，终端里不会有任何可见输出或回显，也不会进 shell history；
//! - 不触发 sudo/审计、不占 MaxSessions，对服务器零额外登录；
//! - 计时的是 transport 往返（不含 shell 启动/命令执行），数值更稳。
//!
//! 未建立 transport 的连接没有可测对象，如实返回 `noTransport`（前端显示「—」），
//! 绝不为了测延迟而新拨号/登录（会触发真实认证与服务器审计）。

use super::*;

/// 单次探测超时：超过即判 `timeout`（前端显示「—」）。
pub(super) const LATENCY_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LatencyState {
    /// 收到服务端应答（成功或「请求不识别」失败都算一次有效往返）。
    Ok,
    /// 超时无应答：链路卡住或服务端不再响应。
    Timeout,
    /// transport 已断开。
    Disconnected,
    /// 该连接当前没有已建立的 transport（未开会话）。
    NoTransport,
}

impl LatencyState {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            LatencyState::Ok => "ok",
            LatencyState::Timeout => "timeout",
            LatencyState::Disconnected => "disconnected",
            LatencyState::NoTransport => "noTransport",
        }
    }
}

/// 一次探测的结果。`rtt_ms` 仅在 `Ok` 时有值。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LatencyOutcome {
    pub state: LatencyState,
    pub rtt_ms: Option<f64>,
}

impl LatencyOutcome {
    fn of(state: LatencyState) -> Self {
        Self {
            state,
            rtt_ms: None,
        }
    }
}

/// 对一个 transport 做一次 ping 计时。泛型 handler 便于用测试服务端验证。
///
/// russh 的 `send_ping` 在连接已死、应答 oneshot 被丢弃时也会返回 `Ok`（且几乎
/// 瞬时），所以返回后必须再确认句柄未关闭，否则会把「断线」误报成「0ms」。
pub(super) async fn ping_handle<H: client::Handler>(
    handle: &Handle<H>,
    timeout: Duration,
) -> LatencyOutcome {
    if handle.is_closed() {
        return LatencyOutcome::of(LatencyState::Disconnected);
    }
    let started = Instant::now();
    match tokio::time::timeout(timeout, handle.send_ping()).await {
        Err(_elapsed) => LatencyOutcome::of(LatencyState::Timeout),
        Ok(Err(_send_error)) => LatencyOutcome::of(LatencyState::Disconnected),
        Ok(Ok(())) => {
            if handle.is_closed() {
                LatencyOutcome::of(LatencyState::Disconnected)
            } else {
                LatencyOutcome {
                    state: LatencyState::Ok,
                    rtt_ms: Some(started.elapsed().as_secs_f64() * 1000.0),
                }
            }
        }
    }
}

impl SshRuntime {
    pub async fn probe_session_latency(&self, session_id: &str) -> Result<Value, String> {
        let session = self.session(session_id).await?;
        let outcome = if session.connected.load(Ordering::Acquire) {
            ping_handle(session.handle.as_ref(), LATENCY_PROBE_TIMEOUT).await
        } else {
            LatencyOutcome::of(LatencyState::Disconnected)
        };
        let mut row = latency_row(&session.connection_id, Some(session_id), outcome);
        row["timings"] = session.connection_timings.clone();
        Ok(row)
    }

    /// `ssh/latency/probe`：探测指定连接（缺省 = 全部已有会话的连接）的 RTT。
    ///
    /// 每个连接只探一个 transport（最新建立且仍连着的会话），并发执行，
    /// 总耗时 ≤ [`LATENCY_PROBE_TIMEOUT`]。只读：不改会话状态、不写任何输出。
    pub async fn probe_latency(&self, requested: Option<Vec<String>>) -> Value {
        // (connection_id → (created_seq, session_id, handle))
        let mut best: HashMap<String, (u64, String, Arc<Handle<SshClient>>)> = HashMap::new();
        {
            let sessions = self.sessions.read().await;
            for (session_id, entry) in sessions.iter() {
                if !entry.connected.load(Ordering::Acquire) {
                    continue;
                }
                let replace = best
                    .get(&entry.connection_id)
                    .is_none_or(|(seq, _, _)| entry.created_seq > *seq);
                if replace {
                    best.insert(
                        entry.connection_id.clone(),
                        (entry.created_seq, session_id.clone(), entry.handle.clone()),
                    );
                }
            }
        }
        let mut targets: Vec<String> = match requested {
            Some(ids) => ids,
            None => best.keys().cloned().collect(),
        };
        targets.sort();
        targets.dedup();

        let mut probes = tokio::task::JoinSet::new();
        let mut results: Vec<Value> = Vec::with_capacity(targets.len());
        for connection_id in targets {
            match best.get(&connection_id) {
                Some((_, session_id, handle)) => {
                    let handle = handle.clone();
                    let session_id = session_id.clone();
                    probes.spawn(async move {
                        let outcome = ping_handle(handle.as_ref(), LATENCY_PROBE_TIMEOUT).await;
                        latency_row(&connection_id, Some(&session_id), outcome)
                    });
                }
                None => results.push(latency_row(
                    &connection_id,
                    None,
                    LatencyOutcome::of(LatencyState::NoTransport),
                )),
            }
        }
        while let Some(joined) = probes.join_next().await {
            if let Ok(row) = joined {
                results.push(row);
            }
        }
        results.sort_by(|a, b| a["connectionId"].as_str().cmp(&b["connectionId"].as_str()));
        json!({ "results": results })
    }
}

fn latency_row(connection_id: &str, session_id: Option<&str>, outcome: LatencyOutcome) -> Value {
    let mut row = json!({
        "connectionId": connection_id,
        "state": outcome.state.as_str(),
        "rttMs": outcome.rtt_ms.map(|value| (value * 10.0).round() / 10.0),
    });
    if let Some(session_id) = session_id {
        row["sessionId"] = Value::from(session_id);
    }
    row
}
