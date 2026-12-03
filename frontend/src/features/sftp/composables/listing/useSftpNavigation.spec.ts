// @vitest-environment happy-dom
// Issue #209：目录跟随（fromTerminal=true）与连接后自动首拉（quiet）失败的
// 安静化——不再走全局错误横幅（sftpError Toast，8s 自动消失），只设面板内
// 软错误态（sftpSoftError）；手动导航失败保持既有全局横幅语义；软条上的
// 重试按手动导航语义重载（再失败落横幅），成功即清软态。
import { ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import type { SftpColumn, SftpEntryKind } from "../../lib/entries/sftpEntries";
import { useSftpNavigation } from "./useSftpNavigation";

type ListingEntry = { uri: string; name: string; kind: SftpEntryKind };

/** 组装最小依赖桩：invoke 可编程应答，横幅/通知/软错误三路 sink 全量暴露。 */
function setupHarness() {
  const invoke = vi.fn<(cmd: string, args: Record<string, unknown>) => Promise<unknown>>();
  (window as unknown as { dbxPlugin: { invoke: typeof invoke } }).dbxPlugin = { invoke };

  const session = ref<{ sessionId?: string } | undefined>({ sessionId: "s1" });
  const sudoMode = ref(false);
  const connected = ref(true);
  const canWrite = ref(true);
  const currentPath = ref("/home/user");
  const entries = ref<ListingEntry[]>([]);
  const loadingFiles = ref(false);
  const sftpError = ref("");
  const sftpErrorOpen = ref(false);
  const sftpErrorKey = ref(0);
  const sftpHomePath = ref("");
  const visibleColumns = ref<SftpColumn[]>([]);
  const followDirectory = ref(true);
  const selectedPath = ref("");
  const directoryTrackingSupported = ref<boolean | undefined>(undefined);
  const notices: string[] = [];
  const showError = vi.fn();

  const nav = useSftpNavigation({
    t: (key, values) => (values?.path !== undefined ? `${key}:${values.path}` : key),
    showNotice: (message) => { notices.push(message); },
    showError,
    session,
    sudoMode,
    connected,
    canWrite,
    currentPath,
    entries,
    loadingFiles,
    sftpError,
    sftpErrorOpen,
    sftpErrorKey,
    sftpHomePath,
    visibleColumns,
    followDirectory,
    directoryParser: { reset: () => undefined },
    selectedPath,
    directoryTrackingSupported,
    clearRowSelection: () => undefined,
    normalizeRemotePath: (path) => path,
    getPendingTerminalInput: () => "",
    persistState: () => undefined,
    refreshDiskUsage: () => undefined,
    persistDirectoryFollowPref: () => undefined,
    resetLinkTargets: () => undefined,
    hydrateLinkTargets: () => undefined,
    closeBookmarksMenu: () => undefined,
  });

  return {
    nav, invoke, notices, showError, sudoMode,
    sftpSoftError: nav.sftpSoftError,
    sftpError, sftpErrorOpen, sftpErrorKey,
    currentPath, entries, loadingFiles,
  };
}

it("保留已加载目录，直到路径栏提交的目录加载成功", async () => {
  const { nav, invoke, currentPath, loadingFiles } = setupHarness();
  invoke.mockRejectedValueOnce(new Error("Permission denied"));
  invoke.mockResolvedValueOnce({ entries: [] });

  nav.beginPathBarEdit();
  nav.pathBarDraft.value = "/restricted";
  nav.submitPathInput();
  await vi.waitFor(() => expect(loadingFiles.value).toBe(false));
  expect(currentPath.value).toBe("/home/user");

  nav.beginPathBarEdit();
  nav.pathBarDraft.value = "/srv";
  nav.submitPathInput();
  await vi.waitFor(() => expect(loadingFiles.value).toBe(false));
  expect(currentPath.value).toBe("/srv");
});

it("保留符号链接身份并识别目录目标，失效链接不拦截列表加载", async () => {
  const h = setupHarness();
  h.invoke.mockResolvedValueOnce({ entries: [
    { uri: "sftp:/home/user/shared", name: "shared", kind: "symlink" },
    { uri: "sftp:/home/user/missing", name: "missing", kind: "symlink" },
    { uri: "sftp:/home/user/notes", name: "notes", kind: "file" },
  ] });
  h.invoke.mockResolvedValueOnce({ kind: "directory" });
  h.invoke.mockRejectedValueOnce(new Error("broken link"));

  await h.nav.loadDirectory();

  expect(h.invoke).toHaveBeenCalledWith("sftp/stat", {
    sessionId: "s1", path: "/home/user/shared", followLinks: true,
  });
  expect(h.invoke).toHaveBeenCalledTimes(3);
  expect(h.entries.value[0]).toMatchObject({ kind: "symlink", targetKind: "directory" });
  expect(h.entries.value[1]).not.toHaveProperty("targetKind");
  expect(h.showError).not.toHaveBeenCalled();
});

describe("useSftpNavigation quiet failure mode (issue #209)", () => {
  it("跟随失败静默：不弹通知/全局横幅，只设面板内软错误", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));

    await h.nav.loadDirectory("/data/target", true);

    expect(h.notices).toEqual([]);
    expect(h.showError).not.toHaveBeenCalled();
    expect(h.sftpError.value).toBe("");
    expect(h.sftpErrorOpen.value).toBe(false);
    expect(h.sftpSoftError.value).not.toBeNull();
    expect(h.sftpSoftError.value?.path).toBe("/data/target");
    expect(h.sftpSoftError.value?.detail).toBe("SFTP operation failed: No such file");
    expect(h.loadingFiles.value).toBe(false);
  });

  it("自动首拉（quiet）失败同样静默", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));

    await h.nav.loadDirectory("/srv", false, true);

    expect(h.notices).toEqual([]);
    expect(h.sftpError.value).toBe("");
    expect(h.sftpErrorOpen.value).toBe(false);
    expect(h.sftpSoftError.value?.path).toBe("/srv");
  });

  it("手动导航失败仍走全局错误横幅（既有语义不变）", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));

    await h.nav.loadDirectory("/other");

    expect(h.sftpError.value).toBe("SFTP operation failed: No such file");
    expect(h.sftpErrorOpen.value).toBe(true);
    expect(h.sftpErrorKey.value).toBe(1);
    expect(h.sftpSoftError.value).toBeNull();
    expect(h.notices).toEqual([]);
  });

  it("软条重试按手动导航语义执行：再失败落全局横幅且软态已清", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));
    await h.nav.loadDirectory("/data/target", true);
    expect(h.sftpSoftError.value).not.toBeNull();

    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));
    h.sftpSoftError.value?.action.run();
    await vi.waitFor(() => expect(h.loadingFiles.value).toBe(false));

    expect(h.sftpSoftError.value).toBeNull();
    expect(h.sftpError.value).toBe("SFTP operation failed: No such file");
    expect(h.sftpErrorOpen.value).toBe(true);
  });

  it("任一后续加载成功即清除软错误", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: No such file"));
    await h.nav.loadDirectory("/data/target", true);
    expect(h.sftpSoftError.value).not.toBeNull();

    h.invoke.mockResolvedValueOnce({ entries: [{ uri: "/ok/a", name: "a", kind: "file" }] });
    await h.nav.loadDirectory("/ok", true);

    expect(h.sftpSoftError.value).toBeNull();
    expect(h.entries.value.map((entry) => entry.name)).toEqual(["a"]);
  });

  it("权限墙仍在软条内给切 sudo 引导：动作切换 sudo 并按手动语义重载", async () => {
    const h = setupHarness();
    h.invoke.mockRejectedValueOnce(new Error("SFTP operation failed: Permission denied"));
    await h.nav.loadDirectory("/root", true);

    expect(h.sftpSoftError.value?.message).toContain("followDirectorySudoHint");
    expect(h.sftpSoftError.value?.action.label).toBe("followDirectorySudoRetry");

    h.invoke.mockResolvedValueOnce({ entries: [] });
    h.sftpSoftError.value?.action.run();
    await vi.waitFor(() => expect(h.loadingFiles.value).toBe(false));

    expect(h.sudoMode.value).toBe(true);
    expect(h.sftpSoftError.value).toBeNull();
    expect(h.notices).toEqual([]);
  });
});
