import type { SftpSanitizedEntry } from "./sftpEntries";
import { pathFromUri } from "../paths/sftpRemotePaths";

const LINK_PROBE_BATCH = 8;

/** 只对链接做跟随 STAT。悬空、循环或不可读链接按原条目显示。 */
export async function resolveSftpLinkTargets(
  entries: SftpSanitizedEntry[],
  sessionId: string,
  sudo: boolean,
  isCurrent: () => boolean,
): Promise<SftpSanitizedEntry[]> {
  const unresolved = entries
    .map((entry, index) => ({ entry, index }))
    .filter(({ entry }) => entry.kind === "symlink" && !entry.targetKind);
  if (!unresolved.length) return entries;

  const resolved = entries.slice();
  for (let offset = 0; offset < unresolved.length && isCurrent(); offset += LINK_PROBE_BATCH) {
    await Promise.allSettled(unresolved.slice(offset, offset + LINK_PROBE_BATCH).map(async ({ entry, index }) => {
      const { kind } = await window.dbxPlugin.invoke<{ kind?: string }>(sudo ? "sudo/stat" : "sftp/stat", {
        sessionId,
        path: pathFromUri(entry.uri),
        followLinks: true,
      });
      if (kind === "directory" || kind === "file") resolved[index] = { ...entry, targetKind: kind };
    }));
  }
  return resolved;
}
