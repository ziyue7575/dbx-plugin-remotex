<script setup lang="ts">
import { computed, ref, type ComponentPublicInstance } from "vue";
import {
  Archive,
  ArrowUp,
  ChevronsLeft,
  ChevronsRight,
  FolderTree,
  Star,
  Check,
  ChevronRight,
  Copy,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FilePlus,
  Files,
  FileText,
  FileUp,
  Folder,
  FolderPlus,
  FolderUp,
  Info,
  Link2,
  Lock,
  PackageOpen,
  Pencil,
  RefreshCw,
  Scissors,
  Search,
  Trash2,
  TriangleAlert,
  X,
} from "@lucide/vue";
import { Popover, PopoverAnchor, PopoverContent } from "../../shared/ui/popover/index";
import WorkbenchGlyph from "../../shared/ui/icons/WorkbenchGlyph.vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../../shared/ui/select/index";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "../../shared/ui/context-menu/index";
import SftpTreePane from "../../features/sftp/components/SftpTreePane.vue";
import { isSftpDirectoryLike, type SftpSanitizedEntry } from "../../features/sftp/lib/entries/sftpEntries";
import type { SftpDetailInfo } from "../../features/sftp/lib/actions/sftpDetails";
import type { SftpFileTreeNode, SftpTreeRow } from "../../features/sftp/lib/tree/sftpFileTree";
import type { SftpSort, SftpSortColumn, SftpTypeFilter } from "../../features/sftp/lib/entries/sftpFileFilters";
import { SFTP_BOOKMARKS_LIMIT, SFTP_BOOKMARK_LABEL_MAX_LENGTH, type SftpBookmark } from "../../features/sftp/lib/paths/sftpBookmarks";
import type { CustomEditor, EditorConfig, KnownEditor } from "../../features/sftp/lib/editor/editorRules";
import type { SftpSoftError } from "../../features/sftp/composables/listing/useSftpNavigation";
import { batchProgressPercent, type BatchProgressState } from "../../features/transfers/lib/sftpBatchProgress";
import type { RemotePathSegment } from "../../features/sftp/lib/paths/remotePathInput";
import { formatBytes } from "../../shared/lib/format";
import { parentPath as remoteParentPath, pathFromUri } from "../../features/sftp/lib/paths/sftpRemotePaths";

/** 右侧 SFTP 工作区面板：路径工具栏（主目录/刷新/跟随/sudo/OTP/
 *  书签管理弹层）、面包屑导航、过滤/批量条、目录树与文件列表、右键菜单、底栏
 *  状态和磁盘用量。状态与 RPC 仍由 App 的 SFTP composables 持有，本组件只
 *  渲染并上抛动作；面板根 <section> 的焦点/拖放/粘贴监听仍留在 App（同节
 *  点还承载指标/容器两个非 SFTP 视图），因此根 ref 语义不变。 */
type DiskUsage = {
  filesystem: string;
  mount: string;
  totalBytes: number;
  usedBytes: number;
  availableBytes: number;
  percentUsed: number;
};
type SftpClipboardState = { mode: "copy" | "cut"; paths: string[]; connectionId: string };
type SftpFileMenu = { entry: SftpSanitizedEntry; selection: string[] };
type TreePaneApi = { scrollPathToTop(path: string): Promise<boolean>; markDropTargetAt(point: { x: number; y: number }): string; resetHostDragCalibration(): void };

const props = defineProps<{
  connectionLatency?: number | null;
  t: (key: string, values?: Record<string, string | number>) => string;
  locale: string;
  connected: boolean;
  loadingFiles: boolean;
  panelSurface: boolean;
  followDirectory: boolean;
  currentPath: string;
  pathBarDraft: string;
  pathBarEditing: boolean;
  pathCrumbs: RemotePathSegment[];
  bookmarkSaving: boolean;
  bookmarkLabelDraft: string;
  bookmarksOpen: boolean;
  sftpBookmarks: SftpBookmark[];
  quickPaths: readonly string[];
  canWrite: boolean;
  sftpClipboard: SftpClipboardState | undefined;
  pasteBusy: boolean;
  sudoMode: boolean;
  sftpSearchDraft: string;
  sftpTypeFilter: SftpTypeFilter;
  sftpShowHidden: boolean;
  sftpFiltersActive: boolean;
  selectedEntries: ReadonlyArray<SftpSanitizedEntry>;
  batchProgress: BatchProgressState | null;
  archiveBusy: boolean;
  batchDeleteSubmitting: boolean;
  sftpSoftError: SftpSoftError | null;
  fileMenu: SftpFileMenu | undefined;
  fileMenuProtected: boolean;
  sftpTreeRows: SftpTreeRow[];
  sftpSort: SftpSort;
  listingNameWidth?: number | null;
  listingColumnWidths?: Readonly<Record<"modified" | "size" | "permissions", number>>;
  onListingColumnResize?: (column: "name" | "modified" | "size" | "permissions", event: PointerEvent) => void;
  toggleSftpSort: (column: SftpSortColumn) => void;
  selectedUriSet: Set<string>;
  selectedPath: string;
  renamingPath: string;
  renameDraft: string;
  renameSubmitting: boolean;
  loadSftpDetails: (entry: SftpSanitizedEntry) => Promise<SftpDetailInfo | null>;
  dragActive: boolean;
  sftpDragDropTarget: string;
  sftpTreeEntries: ReadonlyArray<SftpSanitizedEntry>;
  sftpTreeTotalRows: SftpTreeRow[];
  currentDirectoryCount: number;
  diskUsage: DiskUsage | undefined;
  folderUploadSupported: boolean;
  localCanSave: boolean;
  availableExternalEditors: ReadonlyArray<KnownEditor>;
  editorConfig: EditorConfig;
  isArchiveName: (name: string) => boolean;
  mappedEditorIdFor: (fileName: string) => string;
  /** 路径输入框/树实例以回调回填父级 ref，保持 beginPathBarEdit 聚焦与
   *  目录跟随 scrollPathToTop 的既有语义。 */
  setPathBarInputEl?: (el: HTMLInputElement | null) => void;
  onTreePane?: (api: TreePaneApi | null) => void;
}>();

const emit = defineEmits<{
  (e: "update:pathBarDraft", value: string): void;
  (e: "update:pathBarEditing", value: boolean): void;
  (e: "update:bookmarkLabelDraft", value: string): void;
  (e: "update:bookmarksOpen", value: boolean): void;
  (e: "update:sftpSearchDraft", value: string): void;
  (e: "update:sftpTypeFilter", value: SftpTypeFilter): void;
  (e: "update:fileMenu", value: SftpFileMenu | undefined): void;
  (e: "update:batchDeleteOpen", value: boolean): void;
  (e: "update:deleteTarget", value: SftpSanitizedEntry): void;
  (e: "update:renamingPath", value: string): void;
  (e: "update:sftpDragDropTarget", value: string): void;
  (e: "update:otpPanelOpen", value: boolean): void;
  (e: "load-home"): void;
  (e: "load-directory"): void;
  (e: "set-directory-tracking", enabled: boolean): void;
  (e: "submit-path-input"): void;
  (e: "cancel-path-bar-edit"): void;
  (e: "begin-path-bar-edit"): void;
  (e: "go-to-path", path: string): void;
  (e: "confirm-bookmark-save"): void;
  (e: "toggle-bookmarks-menu"): void;
  (e: "remove-bookmark", bookmark: SftpBookmark): void;
  (e: "paste-clipboard"): void;
  (e: "toggle-sudo-mode"): void;
  (e: "clear-sftp-search"): void;
  (e: "toggle-sftp-show-hidden"): void;
  (e: "batch-archive"): void;
  (e: "clear-row-selection"): void;
  (e: "batch-download"): void;
  (e: "copy-selected-paths"): void;
  (e: "file-area-context-menu", event: MouseEvent): void;
  (e: "toggle-sftp-tree-node", node: SftpFileTreeNode): void;
  (e: "select-tree-entry", entry: SftpSanitizedEntry, event: MouseEvent | KeyboardEvent): void;
  (e: "open-sftp-tree-node", node: SftpFileTreeNode): void;
  (e: "sftp-tree-drop", node: SftpFileTreeNode, event: DragEvent): void;
  (e: "show-file-menu", event: MouseEvent, entry: SftpSanitizedEntry): void;
  (e: "commit-tree-rename", node: SftpFileTreeNode, value: string): void;
  (e: "file-row-keydown", event: KeyboardEvent, entry: SftpSanitizedEntry): void;
  (e: "folder-menu-action", action: "mkdir" | "newFile" | "upload" | "uploadFolder" | "symlink", entry: SftpSanitizedEntry): void;
  (e: "open-entry", entry: SftpSanitizedEntry): void;
  (e: "multi-upload"): void;
  (e: "send-to-session", entries: ReadonlyArray<SftpSanitizedEntry>): void;
  (e: "download-entry", entry: SftpSanitizedEntry, useSudo: boolean, chooseTarget?: boolean): void;
  (e: "refresh-sftp-folder", entry: SftpSanitizedEntry): void;
  (e: "ensure-external-editors"): void;
  (e: "open-with-system-entry", entry: SftpSanitizedEntry): void;
  (e: "open-with-known-entry", entry: SftpSanitizedEntry, editor: KnownEditor): void;
  (e: "open-with-custom-entry", entry: SftpSanitizedEntry, editor: CustomEditor): void;
  (e: "begin-custom-editor-command", entry: SftpSanitizedEntry): void;
  (e: "begin-symlink-edit", entry: SftpSanitizedEntry): void;
  (e: "begin-rename", entry: SftpSanitizedEntry): void;
  (e: "copy-selected-entries", mode: "copy" | "cut"): void;
  (e: "copy-text-to-clipboard", value: string, noticeKey: string): void;
  (e: "begin-chmod", entry: SftpSanitizedEntry): void;
  (e: "open-attributes", entry: SftpSanitizedEntry): void;
  (e: "archive-entry", entry: SftpSanitizedEntry): void;
  (e: "extract-entry", entry: SftpSanitizedEntry): void;
}>();

const pathBarDraftModel = computed({
  get: () => props.pathBarDraft,
  set: (value: string) => emit("update:pathBarDraft", value),
});
const bookmarkLabelDraftModel = computed({
  get: () => props.bookmarkLabelDraft,
  set: (value: string) => emit("update:bookmarkLabelDraft", value),
});
const sftpSearchDraftModel = computed({
  get: () => props.sftpSearchDraft,
  set: (value: string) => emit("update:sftpSearchDraft", value),
});

function setPathBarInputEl(el: Element | ComponentPublicInstance | null) {
  props.setPathBarInputEl?.(el instanceof HTMLInputElement ? el : null);
}

const sidebarOpen = ref(true);
const showQuickPaths = ref(false);
const directoryMenu = ref<SftpSanitizedEntry>();
const directoryPane = ref<TreePaneApi | null>(null);
const noSelection = new Set<string>();
const parentPath = computed(() =>
  props.pathBarEditing || props.currentPath === "/" ? undefined : remoteParentPath(props.currentPath),
);
const currentDirectory = computed<SftpSanitizedEntry>(() => ({
  uri: `sftp:${props.currentPath || "/"}`,
  name: props.pathCrumbs.at(-1)?.name || "/",
  kind: "directory",
}));

function setTreePane(el: Element | ComponentPublicInstance | null) {
  const list = el as unknown as TreePaneApi | null;
  props.onTreePane?.(list && {
    scrollPathToTop: (path) => sidebarOpen.value && !showQuickPaths.value
      ? directoryPane.value?.scrollPathToTop(path) ?? Promise.resolve(false)
      : Promise.resolve(false),
    markDropTargetAt: (point) => list.markDropTargetAt(point),
    resetHostDragCalibration: () => list.resetHostDragCalibration(),
  });
}
</script>

<template>
  <div class="path-toolbar">
    <span v-if="connected && connectionLatency !== undefined" class="mono" :title="t('connectionInfoLatency')">
      {{ connectionLatency === null ? "—" : `${Math.round(connectionLatency)} ms` }}
    </span>
    <button class="icon-button" type="button" :title="t('folderPicker.parentDir')" :aria-label="t('folderPicker.parentDir')" :disabled="!connected || !parentPath" @click="parentPath && emit('go-to-path', parentPath)"><ArrowUp /></button>
    <button class="icon-button icon-amber" :title="t('home')" :aria-label="t('home')" :disabled="!connected" @click="emit('load-home')"><WorkbenchGlyph name="home" /></button>
    <button class="icon-button icon-cyan" :title="t('refresh')" :aria-label="t('refresh')" :disabled="!connected || loadingFiles" @click="emit('load-directory')"><WorkbenchGlyph name="refresh" :class="{ spinning: loadingFiles }" /></button>
    <!-- 跟随终端目录：开启时高亮图标，关闭时弱化；偏好与主终端 cwd 同步逻辑不变。 -->
    <button
      class="icon-button"
      :class="followDirectory ? 'icon-emerald is-active' : 'icon-neutral'"
      :title="t('followTerminal')"
      :aria-label="t('followTerminal')"
      :aria-pressed="followDirectory"
      :disabled="!connected || panelSurface"
      @click="emit('set-directory-tracking', !followDirectory)"
    >
      <WorkbenchGlyph :name="followDirectory ? 'follow' : 'follow-off'" />
    </button>
    <!-- #54 路径栏双态：非编辑态把当前路径渲染成可点击分段（末段为当前位置），
         点击分段直接回跳、点击分段外区域进入编辑；编辑态是原先的完整输入框，
         提交后回到分段展示。分段切分走 remotePathInput（有单测）。 -->
    <div class="path-bar">
      <input
        v-show="pathBarEditing"
        :ref="setPathBarInputEl"
        v-model="pathBarDraftModel"
        spellcheck="false"
        @keydown.enter="emit('submit-path-input')"
        @keydown.esc="emit('cancel-path-bar-edit')"
        @blur="emit('update:pathBarEditing', false)"
      />
      <nav v-show="!pathBarEditing" class="path-crumbs" tabindex="0" @click="emit('begin-path-bar-edit')" @keydown.enter.self.prevent="emit('begin-path-bar-edit')">
        <template v-for="(crumb, index) in pathCrumbs" :key="crumb.path">
          <!-- 根段本身显示为 "/"，其后不再渲染分隔符，避免「// home」双斜杠 -->
          <span v-if="index && pathCrumbs[index - 1].name !== '/'" class="path-crumb-sep" aria-hidden="true">/</span>
          <button v-if="index < pathCrumbs.length - 1" class="path-crumb mono" :title="crumb.path" @click.stop="emit('go-to-path', crumb.path)">{{ crumb.name }}</button>
          <span v-else class="path-crumb current mono" :title="crumb.path" aria-current="location">{{ crumb.name }}</span>
        </template>
      </nav>
    </div>
    <!-- 书签管理弹层（2026-10-29 重做）：单一入口承载「收藏当前路径 + 书签列表 +
         快捷路径」——独立「收藏此路径」按钮与二次弹层已移除；打开即预填当前路径
         末段作为名称，回车/点星标即收藏，列表行点击跳转、行尾删除。 -->
    <div>
      <Popover :open="bookmarksOpen" @update:open="(open) => { if (!open) emit('update:bookmarksOpen', false); }">
        <PopoverAnchor as-child>
          <button class="icon-button icon-amber" :title="t('sftpBookmark.title')" :aria-label="t('sftpBookmark.title')" :disabled="!connected" @pointerdown.stop @click.stop="emit('toggle-bookmarks-menu')"><WorkbenchGlyph name="bookmark-list" /></button>
        </PopoverAnchor>
        <PopoverContent class="popover bookmark-list-popover" align="end" :side-offset="5">
          <div class="bookmark-head">
            <strong>{{ t("sftpBookmark.title") }}</strong>
            <span class="bookmark-count mono">{{ sftpBookmarks.length }}/{{ SFTP_BOOKMARKS_LIMIT }}</span>
          </div>
          <div class="bookmark-save">
            <span class="bookmark-save-path mono" :title="currentPath">{{ currentPath }}</span>
            <div class="bookmark-save-row">
              <input v-model="bookmarkLabelDraftModel" class="bookmark-label-input mono" :maxlength="SFTP_BOOKMARK_LABEL_MAX_LENGTH" spellcheck="false" :placeholder="t('sftpBookmark.namePlaceholder')" :disabled="bookmarkSaving" @keydown.enter="emit('confirm-bookmark-save')" />
              <button class="bookmark-save-btn" :title="t('sftpBookmark.add')" :aria-label="t('sftpBookmark.add')" :disabled="bookmarkSaving" @click="emit('confirm-bookmark-save')"><WorkbenchGlyph name="bookmark-add" /></button>
            </div>
          </div>
          <template v-if="sftpBookmarks.length">
            <div v-for="bookmark in sftpBookmarks" :key="bookmark.id" class="bookmark-row">
              <button class="bookmark-open mono" :title="bookmark.path" :aria-label="`${bookmark.label} · ${bookmark.path}`" @click="emit('go-to-path', bookmark.path)">
                <span class="bookmark-label">{{ bookmark.label }}</span>
                <span class="bookmark-path">{{ bookmark.path }}</span>
              </button>
              <button class="bookmark-delete" :title="t('delete')" :aria-label="t('delete')" @click.stop="emit('remove-bookmark', bookmark)"><Trash2 /></button>
            </div>
          </template>
          <div v-else class="empty compact">{{ t("sftpBookmark.empty") }}</div>
          <strong class="popover-section-title">{{ t("sftpQuickPath.title") }}</strong>
          <button v-for="item in quickPaths" :key="item" class="path-item mono" :title="item" :aria-label="item" @click="emit('go-to-path', item)">{{ item }}</button>
        </PopoverContent>
      </Popover>
    </div>
    <!-- 文件操作：粘贴 → OTP → sudo（sudo 是模式开关，固定在最右缘）。 -->
    <button class="icon-button" :title="t('sftpPaste.action')" :aria-label="t('sftpPaste.action')" :disabled="!connected || !canWrite || !sftpClipboard || pasteBusy" @click="emit('paste-clipboard')"><WorkbenchGlyph name="paste" /></button>
    <button class="icon-button icon-cyan" type="button" :title="t('upload')" :aria-label="t('upload')" :disabled="!connected || !canWrite || loadingFiles || pathBarEditing" @click="emit('folder-menu-action', 'upload', currentDirectory)"><FileUp /></button>
    <button class="icon-button" type="button" :title="t('sftpRelay.multiUpload')" :aria-label="t('sftpRelay.multiUpload')" :disabled="!connected" @click="emit('multi-upload')"><Files /></button>
    <button v-if="folderUploadSupported" class="icon-button icon-cyan" type="button" :title="t('folderUpload.action')" :aria-label="t('folderUpload.action')" :disabled="!connected || !canWrite || loadingFiles || pathBarEditing" @click="emit('folder-menu-action', 'uploadFolder', currentDirectory)"><FolderUp /></button>
    <button class="icon-button icon-amber" type="button" :title="t('newFolder')" :aria-label="t('newFolder')" :disabled="!connected || !canWrite || loadingFiles || pathBarEditing" @click="emit('folder-menu-action', 'mkdir', currentDirectory)"><FolderPlus /></button>
    <button class="icon-button icon-amber" type="button" :title="t('sftpNewFile.action')" :aria-label="t('sftpNewFile.action')" :disabled="!connected || !canWrite || loadingFiles || pathBarEditing" @click="emit('folder-menu-action', 'newFile', currentDirectory)"><FilePlus /></button>
    <button class="icon-button icon-violet" :title="t('otpPanel.title')" :aria-label="t('otpPanel.title')" @click="emit('update:otpPanelOpen', true)"><WorkbenchGlyph name="otp-key" /></button>
    <button
      class="sudo-toggle"
      :class="{ 'is-on': sudoMode }"
      type="button"
      :aria-pressed="sudoMode"
      :title="!canWrite ? t('readOnly') : t('sudo.modeHint')"
      :disabled="!connected || !canWrite"
      @click="emit('toggle-sudo-mode')"
    >sudo</button>
  </div>
  <div class="sftp-body">
    <aside v-show="sidebarOpen" id="sftp-directory-sidebar" class="sftp-directory-sidebar" :aria-label="t('sftpSide.tree')">
      <div class="sftp-directory-heading">
        <button class="icon-button" type="button" :class="{ 'is-active': !showQuickPaths }" :aria-pressed="!showQuickPaths" :title="t('sftpSide.tree')" :aria-label="t('sftpSide.tree')" @click="showQuickPaths = false"><FolderTree /></button>
        <button class="icon-button" type="button" :class="{ 'is-active': showQuickPaths }" :aria-pressed="showQuickPaths" :title="t('sftpSide.quick')" :aria-label="t('sftpSide.quick')" @click="showQuickPaths = true"><Star /></button>
        <span></span>
        <button class="icon-button" type="button" :title="t('sftpSide.collapse')" :aria-label="t('sftpSide.collapse')" aria-controls="sftp-directory-sidebar" aria-expanded="true" @click="sidebarOpen = false"><ChevronsLeft /></button>
      </div>
      <div v-if="showQuickPaths" class="sftp-directory-shortcuts">
        <button v-for="bookmark in sftpBookmarks" :key="bookmark.id" type="button" :title="bookmark.path" :disabled="!connected" @click="emit('go-to-path', bookmark.path)"><Star />{{ bookmark.label }}</button>
        <button v-for="path in quickPaths" :key="path" type="button" :title="path" :disabled="!connected" @click="emit('go-to-path', path)"><Folder />{{ path }}</button>
      </div>
      <ContextMenu v-else>
        <ContextMenuTrigger class="contents">
          <SftpTreePane
            ref="directoryPane"
            mode="navigation"
            :rows="sftpTreeTotalRows"
            :follow-padding="followDirectory"
            :selected-uris="noSelection"
            selected-path=""
            :current-path="currentPath"
            renaming-path=""
            rename-draft=""
            :rename-submitting="false"
            :t="t"
            :locale="locale"
            @toggle="(node) => emit('toggle-sftp-tree-node', node)"
            @open="(node) => emit('open-sftp-tree-node', node)"
            @context="(node) => { directoryMenu = node.entry; }"
            @contextmenu="(event: MouseEvent) => { if (!(event.target as HTMLElement).closest('.sftp-tree-row')) directoryMenu = undefined; }"
          />
        </ContextMenuTrigger>
        <ContextMenuContent>
          <template v-if="directoryMenu">
            <ContextMenuItem @select="emit('go-to-path', pathFromUri(directoryMenu.uri))"><Folder />{{ t("openFolder") }}</ContextMenuItem>
            <ContextMenuItem :disabled="!connected || loadingFiles" @select="emit('refresh-sftp-folder', directoryMenu)"><RefreshCw />{{ t("refresh") }}</ContextMenuItem>
            <ContextMenuItem @select="emit('copy-text-to-clipboard', pathFromUri(directoryMenu.uri), 'sftpCopy.copiedPath')"><Copy />{{ t("sftpCopy.copyPath") }}</ContextMenuItem>
          </template>
          <ContextMenuItem v-else :disabled="!connected || loadingFiles" @select="emit('load-directory')"><RefreshCw />{{ t("refresh") }}</ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    </aside>
    <div class="sftp-main">
    <div class="sftp-filter-bar">
      <button v-if="!sidebarOpen" class="icon-button" type="button" :title="t('sftpSide.expand')" :aria-label="t('sftpSide.expand')" aria-controls="sftp-directory-sidebar" aria-expanded="false" @click="sidebarOpen = true"><ChevronsRight /></button>
      <label class="sftp-search-input">
        <Search />
        <input v-model="sftpSearchDraftModel" type="search" :placeholder="t('sftpSearch.placeholder')" spellcheck="false" />
        <button v-if="sftpSearchDraft" class="sftp-search-clear" :title="t('cancel')" :aria-label="t('cancel')" @click.prevent="emit('clear-sftp-search')"><X /></button>
      </label>
      <Select :model-value="sftpTypeFilter" @update:model-value="(v) => emit('update:sftpTypeFilter', v as SftpTypeFilter)">
        <SelectTrigger size="xs" class="sftp-type-filter" :title="t('sftpFilter.all')">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("sftpFilter.all") }}</SelectItem>
          <SelectItem value="directory">{{ t("sftpFilter.folders") }}</SelectItem>
          <SelectItem value="file">{{ t("sftpFilter.files") }}</SelectItem>
        </SelectContent>
      </Select>
      <button
        class="icon-button sftp-hidden-toggle"
        :class="{ 'is-active': sftpShowHidden }"
        :title="sftpShowHidden ? t('sftpFilter.hideHidden') : t('sftpFilter.showHidden')" :aria-label="sftpShowHidden ? t('sftpFilter.hideHidden') : t('sftpFilter.showHidden')"
        :aria-pressed="sftpShowHidden"
        @click="emit('toggle-sftp-show-hidden')"
      >
        <Eye v-if="sftpShowHidden" />
        <EyeOff v-else />
      </button>
    </div>
    <div v-if="selectedEntries.length > 1" class="sftp-batch-bar">
      <span>{{ t("sftpBatch.selected", { count: selectedEntries.length }) }}</span>
      <template v-if="batchProgress">
        <progress class="batch-progress-bar" :value="batchProgressPercent(batchProgress)" max="100" />
        <span class="batch-progress mono">{{ t("sftpBatch.progress", { done: batchProgress.done, total: batchProgress.total }) }}</span>
      </template>
      <button @click="emit('batch-download')"><Download />{{ t("download") }}</button>
      <button @click="emit('copy-selected-paths')"><Copy />{{ t("sftpCopy.copySelected") }}</button>
      <button :disabled="!canWrite || archiveBusy || batchDeleteSubmitting" @click="emit('batch-archive')"><Archive />{{ t("sftpBatch.archive") }}</button>
      <button class="danger" :disabled="!canWrite || archiveBusy || batchDeleteSubmitting" @click="emit('update:batchDeleteOpen', true)"><Trash2 />{{ t("sftpBatch.delete") }}</button>
      <button @click="emit('clear-row-selection')"><X />{{ t("sftpBatch.clear") }}</button>
    </div>
    <!-- #209 目录跟随/连接后自动首拉失败的安静态：不弹全局错误横幅，
         在面板内给一条低调的软提示（原始错误进悬停 tooltip）+ 重试按钮。
         重试按手动导航语义执行（再失败才落全局横幅），成功或任一后续
         手动导航成功即清除；断开会话时一并清除。 -->
    <div v-if="sftpSoftError" class="sftp-soft-error" role="status" :title="sftpSoftError.detail">
      <TriangleAlert class="sftp-soft-error-icon" />
      <span class="sftp-soft-error-text">{{ sftpSoftError.message }}</span>
      <button class="sftp-soft-error-action" @click="sftpSoftError.action.run()">{{ sftpSoftError.action.label }}</button>
    </div>
    <!-- 行右键（文件操作）与空白处右键（新建/刷新）共用同一 ContextMenu 根：
         行事件由 SftpTreePane 上抛 showFileMenu 设置负载，空白区由
         onFileAreaContextMenu 兜底；定位/碰撞/Esc/外点关闭均由 reka 承担。
         树行 contextmenu 不 preventDefault，好让事件继续到本触发器。 -->
    <ContextMenu :open="!!fileMenu" @update:open="(open) => { if (!open) emit('update:fileMenu', undefined); }">
      <ContextMenuTrigger class="contents">
        <SftpTreePane
          :ref="setTreePane"
          mode="listing"
          :sort="sftpSort"
          :listing-name-width="listingNameWidth"
          :listing-column-widths="listingColumnWidths"
          :on-listing-column-resize="onListingColumnResize"
          @sort="toggleSftpSort"
          :rows="sftpTreeRows"
          :selected-uris="selectedUriSet"
          :selected-path="selectedPath"
          :current-path="currentPath"
          :renaming-path="renamingPath"
          :rename-draft="renameDraft"
          :rename-submitting="renameSubmitting"
          :t="t"
          :locale="locale"
          :load-details="loadSftpDetails"
          :external-drag-active="dragActive"
          :empty-text="sftpFiltersActive ? t('sftpSearch.noMatch') : ''"
          @contextmenu="(event: MouseEvent) => emit('file-area-context-menu', event)"
          @select="(entry, event) => emit('select-tree-entry', entry, event)"
          @open="(node) => emit('open-sftp-tree-node', node)"
          @drop-on="(node, event) => emit('sftp-tree-drop', node, event)"
          @drop-target-change="(path) => emit('update:sftpDragDropTarget', path)"
          @context="(node, event) => emit('show-file-menu', event, node.entry)"
          @rename-commit="(node, value) => emit('commit-tree-rename', node, value)"
          @rename-cancel="emit('update:renamingPath', '')"
          @row-keydown="(node, event) => emit('file-row-keydown', event, node.entry)"
        />
      </ContextMenuTrigger>
      <ContextMenuContent>
          <!-- 多选感知：右键时已多选（selection > 1）→ 菜单整体切换为批量区，单项动作隐藏 -->
          <template v-if="fileMenu && !fileMenuProtected && fileMenu.selection.length > 1">
            <ContextMenuItem @select="emit('batch-download')"><Download />{{ t("download") }}</ContextMenuItem>
            <ContextMenuItem :disabled="!canWrite || archiveBusy || batchDeleteSubmitting" @select="emit('batch-archive')"><Archive />{{ t("sftpBatch.archive") }}</ContextMenuItem>
            <ContextMenuItem variant="destructive" :disabled="!canWrite || archiveBusy || batchDeleteSubmitting" @select="emit('update:batchDeleteOpen', true)"><Trash2 />{{ t("sftpBatch.delete") }}</ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem @select="emit('copy-selected-paths')"><Copy />{{ t("sftpCopy.copySelected") }}</ContextMenuItem>
            <!-- 多选态右键命中的是文件夹时，仍提供该目录下的新建/上传。 -->
            <template v-if="fileMenu.entry.kind === 'directory'">
              <ContextMenuSeparator />
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'mkdir', fileMenu.entry)"><FolderPlus />{{ t("newFolder") }}</ContextMenuItem>
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'newFile', fileMenu.entry)"><FilePlus />{{ t("sftpNewFile.action") }}</ContextMenuItem>
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'symlink', fileMenu.entry)"><Link2 />{{ t("symlink.createAction") }}</ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'upload', fileMenu.entry)"><FileUp />{{ t("upload") }}</ContextMenuItem>
              <ContextMenuItem v-if="folderUploadSupported" :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'uploadFolder', fileMenu.entry)"><FolderUp />{{ t("folderUpload.action") }}</ContextMenuItem>
            </template>
          </template>
          <template v-else-if="fileMenu">
            <ContextMenuItem v-if="isSftpDirectoryLike(fileMenu.entry)" @select="emit('go-to-path', pathFromUri(fileMenu.entry.uri))"><Folder />{{ t("openFolder") }}</ContextMenuItem>
            <ContextMenuItem v-else-if="fileMenu.entry.kind === 'file'" @select="emit('open-entry', fileMenu.entry)"><FileText />{{ t("preview") }}</ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'file' || fileMenu.entry.kind === 'directory'" @select="emit('download-entry', fileMenu.entry, sudoMode && canWrite && fileMenu.entry.kind === 'file')"><Download />{{ t("download") }}</ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'file' || fileMenu.entry.kind === 'directory'" @select="emit('download-entry', fileMenu.entry, sudoMode && canWrite && fileMenu.entry.kind === 'file', true)"><Download />{{ t("downloadTo") }}</ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'file' || fileMenu.entry.kind === 'directory'" @select="emit('send-to-session', fileMenu.selection.length > 1 ? selectedEntries : [fileMenu.entry])">
              {{ t("sftpRelay.action") }}
            </ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'directory'" :disabled="!connected || loadingFiles" @select="emit('refresh-sftp-folder', fileMenu.entry)"><RefreshCw />{{ t("refresh") }}</ContextMenuItem>
            <!-- 文件夹行右键：新建/上传落在被右键的目录内（不是面板当前目录）。 -->
            <template v-if="fileMenu.entry.kind === 'directory'">
              <ContextMenuSeparator />
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'mkdir', fileMenu.entry)"><FolderPlus />{{ t("newFolder") }}</ContextMenuItem>
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'newFile', fileMenu.entry)"><FilePlus />{{ t("sftpNewFile.action") }}</ContextMenuItem>
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'symlink', fileMenu.entry)"><Link2 />{{ t("symlink.createAction") }}</ContextMenuItem>
              <ContextMenuSeparator />
              <ContextMenuItem :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'upload', fileMenu.entry)"><FileUp />{{ t("upload") }}</ContextMenuItem>
              <ContextMenuItem v-if="folderUploadSupported" :disabled="!connected || !canWrite" @select="emit('folder-menu-action', 'uploadFolder', fileMenu.entry)"><FolderUp />{{ t("folderUpload.action") }}</ContextMenuItem>
              <ContextMenuSeparator />
            </template>
            <!-- 以 root 下载（M14-C DownloadSudo）：root 大文件二进制下载，读只读门禁
                 与 sudo 族一致（sidecar 对只读连接 fail closed，这里 canWrite 同步禁用）。
                 sudo 模式下默认「下载」已自动换 sudo 车道（UploadSudo/DownloadSudo
                 同一判定），该项隐藏避免重复入口。 -->
            <ContextMenuItem v-if="fileMenu.entry.kind === 'file' && !sudoMode" :disabled="!canWrite" @select="emit('download-entry', fileMenu.entry, true)"><Download />{{ t("sudoDownload.action") }}</ContextMenuItem>
            <!-- 外部编辑器打开方式（编辑器映射增强）：唯一入口——独立
                 「在外部编辑器中打开」已并入子菜单（首项系统默认即原
                 行为），避免双入口语义冲突。web/docker 的 sidecar 不在
                 本机，监听与回传都不可用，localCanSave 未探测到前保持
                 禁用；选中即开（一次性，不写关联），关联管理在设置弹窗
                 「外部编辑器」区。勾选标识当前映射解析命中，右对齐。 -->
            <ContextMenuSub v-if="fileMenu.entry.kind === 'file'" @update:open="(open: boolean) => { if (open) emit('ensure-external-editors'); }">
              <ContextMenuSubTrigger :disabled="!canWrite || !localCanSave" class="gap-2"><ExternalLink />{{ t("sftpEdit.openWith") }}<ChevronRight class="ml-auto opacity-60" /></ContextMenuSubTrigger>
              <ContextMenuSubContent class="min-w-52">
                <ContextMenuItem :disabled="!canWrite || !localCanSave" @select="emit('open-with-system-entry', fileMenu.entry)">{{ t("sftpEdit.systemDefault") }}<Check v-if="!mappedEditorIdFor(fileMenu.entry.name)" class="ml-auto" /></ContextMenuItem>
                <template v-if="availableExternalEditors.length">
                  <ContextMenuSeparator />
                  <ContextMenuItem v-for="editor in availableExternalEditors" :key="`known-${editor.id}`" :disabled="!canWrite || !localCanSave" @select="emit('open-with-known-entry', fileMenu.entry, editor)">{{ editor.name }}<Check v-if="mappedEditorIdFor(fileMenu.entry.name) === editor.id" class="ml-auto" /></ContextMenuItem>
                </template>
                <template v-if="editorConfig.customEditors.length">
                  <ContextMenuSeparator />
                  <ContextMenuItem v-for="editor in editorConfig.customEditors" :key="`custom-${editor.id}`" :disabled="!canWrite || !localCanSave" @select="emit('open-with-custom-entry', fileMenu.entry, editor)">{{ editor.name }}<Check v-if="mappedEditorIdFor(fileMenu.entry.name) === editor.id" class="ml-auto" /></ContextMenuItem>
                </template>
                <ContextMenuSeparator />
                <ContextMenuItem :disabled="!canWrite || !localCanSave" @select="emit('begin-custom-editor-command', fileMenu.entry)"><Pencil />{{ t("sftpEdit.customCommand") }}</ContextMenuItem>
              </ContextMenuSubContent>
            </ContextMenuSub>
            <!-- 符号链接改指向（P2-6）：读取现有 target 预填后 update。 -->
            <ContextMenuItem v-if="fileMenu.entry.kind === 'symlink'" :disabled="!canWrite" @select="emit('begin-symlink-edit', fileMenu.entry)"><Link2 />{{ t("symlink.editAction") }}</ContextMenuItem>
            <ContextMenuItem :disabled="!canWrite || fileMenuProtected" @select="emit('begin-rename', fileMenu.entry)"><Pencil />{{ t("rename") }}</ContextMenuItem>
            <ContextMenuItem @select="emit('copy-selected-entries', 'copy')"><Copy />{{ t("sftpCopy.copy") }}</ContextMenuItem>
            <ContextMenuItem :disabled="!canWrite || fileMenuProtected" @select="emit('copy-selected-entries', 'cut')"><Scissors />{{ t("sftpCopy.cut") }}</ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem @select="emit('copy-text-to-clipboard', pathFromUri(fileMenu.entry.uri), 'sftpCopy.copiedPath')"><Copy />{{ t("sftpCopy.copyPath") }}</ContextMenuItem>
            <ContextMenuItem @select="emit('copy-text-to-clipboard', fileMenu.entry.name, 'sftpCopy.copiedName')"><FileText />{{ t("sftpCopy.copyName") }}</ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem :disabled="!canWrite || fileMenuProtected" @select="emit('begin-chmod', fileMenu.entry)"><Lock />{{ t("permissionsEdit") }}</ContextMenuItem>
            <ContextMenuItem @select="emit('open-attributes', fileMenu.entry)"><Info />{{ t("sftpAttrs.action") }}</ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'directory' || (fileMenu.entry.kind === 'file' && !isArchiveName(fileMenu.entry.name))" :disabled="!canWrite || archiveBusy || fileMenuProtected" @select="emit('archive-entry', fileMenu.entry)"><Archive />{{ t("archive.action") }}</ContextMenuItem>
            <ContextMenuItem v-if="fileMenu.entry.kind === 'file' && isArchiveName(fileMenu.entry.name)" :disabled="!canWrite || archiveBusy" @select="emit('extract-entry', fileMenu.entry)"><PackageOpen />{{ t("extract.action") }}</ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem variant="destructive" :disabled="!canWrite || fileMenuProtected" @select="emit('update:deleteTarget', fileMenu.entry)"><Trash2 />{{ t("delete") }}</ContextMenuItem>
          </template>
        </ContextMenuContent>
      </ContextMenu>
      <footer class="file-footer"><span>{{ sftpFiltersActive ? t("sftpSearch.footerMatch", { matched: sftpTreeEntries.length, total: currentDirectoryCount }) : t("items", { count: sftpTreeEntries.length }) }}</span><span v-if="diskUsage" :title="`${diskUsage.filesystem} → ${diskUsage.mount}`">{{ formatBytes(diskUsage.availableBytes) }} {{ t("diskFreeOf", { total: formatBytes(diskUsage.totalBytes) }) }}</span><span>{{ currentPath }}</span></footer>
    </div>
  </div>
  <div v-if="dragActive" class="drop-overlay">
    <FileUp />
    <strong>{{ t("upload") }}<template v-if="sftpDragDropTarget"> · {{ sftpDragDropTarget }}</template></strong>
  </div>
</template>

<style scoped src="./SftpWorkspacePanel.css"></style>
