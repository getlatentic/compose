import { create } from "zustand";
import { type WorkspaceState } from "./store/types";
import { createLifecycleSlice } from "./store/lifecycleSlice";
import { createFilesSlice } from "./store/filesSlice";
import { createFileOpsSlice } from "./store/fileOpsSlice";
import { createFileSaveSlice } from "./store/fileSaveSlice";
import { createLooseFilesSlice } from "./store/looseFilesSlice";
import { createFsEventsSlice } from "./store/fsEventsSlice";
import { createDuplicateSlice } from "./store/duplicateSlice";
import { createMoveBetweenSlice } from "./store/moveBetweenSlice";
import { createMoveFolderSlice } from "./store/moveFolderSlice";
import { createCommentsSlice } from "./store/commentsSlice";
import { createChatSlice } from "./store/chatSlice";
import { createReviewMarginSlice } from "./store/reviewMarginSlice";
import { createConversationsSlice } from "./store/conversationsSlice";
import { createNavSlice } from "./store/navSlice";
import { createOnboardingSlice } from "./store/onboardingSlice";
import { bootSeed } from "./store/bootPayload";
import { closeNotesLetGo } from "./store/openNotes";

// Public surface preserved for existing importers of this module.
export type { HarnessRunOptions, NavEntry } from "./store/types";
export {
  editGuardFor,
  harnessCapabilitiesOf,
  harnessExtraArgs,
  supportsConnectors,
  supportsPermissionMode,
} from "./store/harnessConfig";
export { reviewChangeToDraft } from "./store/reviewFlow";

/**
 * The window-local workspace store. Its state is split into focused slices
 * under ./store — each `create*Slice(set, get)` returns one concern's actions,
 * all sharing the same `set`/`get` so cross-slice calls (e.g. saveActiveFile →
 * rebuildWorkspaceIndex) work. See docs/workspace-store-split.md.
 */
export const useWorkspaceStore = create<WorkspaceState>((set, get) => ({
  ...createLifecycleSlice(set, get),
  ...createFilesSlice(set, get),
  ...createFileOpsSlice(set, get),
  ...createFileSaveSlice(set, get),
  ...createLooseFilesSlice(set, get),
  ...createFsEventsSlice(set, get),
  ...createDuplicateSlice(set, get),
  ...createMoveBetweenSlice(set, get),
  ...createMoveFolderSlice(set, get),
  ...createCommentsSlice(set, get),
  ...createChatSlice(set, get),
  ...createReviewMarginSlice(set, get),
  ...createConversationsSlice(set, get),
  ...createNavSlice(set, get),
  ...createOnboardingSlice(set, get),
  // Last, so the launch payload's workspaces / tree / open document override
  // the slices' empty defaults and are present at the first render.
  ...bootSeed(),
}));

useWorkspaceStore.subscribe(closeNotesLetGo);
