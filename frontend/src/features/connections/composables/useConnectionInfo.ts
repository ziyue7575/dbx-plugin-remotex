import { ref, watch, type Ref } from "vue";

export interface ConnectionTiming { name: string; tookMs: number; atMs: number }

/** 连接信息与 SSH transport 往返延迟。 */
export function useConnectionInfo(options: {
  t: (key: string, values?: Record<string, string | number>) => string;
  session: Ref<{ sessionId?: string } | undefined>;
  connectionReadOnly: Ref<boolean>;
}) {
  const { session, connectionReadOnly } = options;

const connectionInfoOpen = ref(false);
const connectionLatency = ref<number | null>(null);
const connectionTimings = ref<ConnectionTiming[]>([]);
const connectionLatencyBusy = ref(false);
const connectionLatencyFailed = ref(false);
// 认证方式只读名称（来自 ssh/sessions/list 的 authMethod；仅方法名，无凭据）。
const connectionAuthMethod = ref("");

async function refreshConnectionAuthMethod() {
  const sessionId = session.value?.sessionId;
  if (!sessionId) return;
  try {
    const result = await window.dbxPlugin.invoke<{ sessions: Array<{ sessionId?: string; authMethod?: string; readOnly?: boolean }> }>(
      "ssh/sessions/list",
      {},
      { timeoutMs: 15_000 },
    );
    const mine = result.sessions?.find((row) => row.sessionId === sessionId);
    connectionAuthMethod.value = typeof mine?.authMethod === "string" && mine.authMethod ? mine.authMethod : "";
    connectionReadOnly.value = mine?.readOnly === true;
  } catch {
    connectionAuthMethod.value = "";
  }
}

// 仅在有 SSH 会话时轮询。会话切换后丢弃旧探测结果。
let probeEpoch = 0;
async function measureLatency() {
  const sessionId = session.value?.sessionId;
  if (!sessionId || connectionLatencyBusy.value) return;
  const epoch = probeEpoch;
  connectionLatencyBusy.value = true;
  connectionLatencyFailed.value = false;
  try {
    const result = await window.dbxPlugin.invoke<{ rttMs?: number | null; timings?: ConnectionTiming[] }>(
      "ssh/latency/probe", { sessionId }, { timeoutMs: 5_000 },
    );
    if (probeEpoch !== epoch) return;
    connectionTimings.value = Array.isArray(result.timings) ? result.timings : [];
    connectionLatency.value = typeof result.rttMs === "number" ? result.rttMs : null;
    connectionLatencyFailed.value = connectionLatency.value === null;
  } catch {
    if (probeEpoch !== epoch) return;
    connectionLatency.value = null;
    connectionLatencyFailed.value = true;
  } finally {
    if (probeEpoch === epoch) connectionLatencyBusy.value = false;
  }
}

watch(() => session.value?.sessionId, (sessionId, _, onCleanup) => {
  probeEpoch += 1;
  connectionTimings.value = [];
  connectionLatency.value = null;
  connectionLatencyFailed.value = false;
  connectionLatencyBusy.value = false;
  if (!sessionId) return;
  void measureLatency();
  const timer = window.setInterval(() => void measureLatency(), 5_000);
  onCleanup(() => {
    window.clearInterval(timer);
    probeEpoch += 1;
  });
}, { immediate: true });


  return {
    connectionInfoOpen,
    connectionLatency,
    connectionTimings,
    connectionLatencyBusy,
    connectionLatencyFailed,
    connectionAuthMethod,
    refreshConnectionAuthMethod,
    measureLatency,
  };
}
