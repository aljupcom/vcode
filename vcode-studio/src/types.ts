export interface DirEntryDto {
  name: string;
  path: string;
  is_dir: boolean;
  child_count: number;
}

export interface SearchHit {
  file_path: string;
  rel_path: string;
  line: number;
  preview: string;
}

export interface SnapshotMeta {
  id: string;
  file_path: string;
  rel_path: string;
  reason: string;
  timestamp: number;
  bytes: number;
}

export interface TerminalOutput {
  stdout: string;
  stderr: string;
  exit_code: number;
  new_cwd: string;
}

export interface WorkspaceFileDto {
  name: string;
  rel_path: string;
  full_path: string;
}

export interface SymbolDto {
  kind: string;
  name: string;
  line: number;
}

export interface UpdateCheckDto {
  current_version: string;
  latest_version: string;
  current_commit: string;
  latest_commit: string;
  update_available: boolean;
  release_notes: string;
  download_url: string;
  published_at: string;
}

export interface StreamMetrics {
  transport: string;
  ttft_ms: number;
  chunks: number;
  tok_per_sec: number;
}

export interface StudioSettings {
  provider: string;
  api_url: string;
  api_key: string;
  model: string;
  transport_mode: string;
  socketio_event: string;
  last_folder: string | null;
  font_size: number;
  font_family: string;
  theme: string;
  word_wrap: boolean;
  minimap: boolean;
  line_numbers: boolean;
  tab_size: number;
  auto_save: boolean;
  default_shell: string;
}

export interface EditorTab {
  path: string;
  name: string;
  content: string;
  savedContent: string;
  language: string;
  cursorLine: number;
  cursorCol: number;
}

export interface ChatAttachment {
  id: string;
  file_name: string;
  rel_path: string;
  full_path: string;
  start_line: number;
  end_line: number;
  code: string;
}

export interface MemoryNote {
  title: string;
  content: string;
}

export interface ProjectMemory {
  rules: string[];
  notes: MemoryNote[];
}

export interface CachedFileSummary {
  rel_path: string;
  lines: number;
  symbols: string[];
}

export interface WorkspaceCacheDto {
  file_count: number;
  symbol_count: number;
  updated_at: number;
  files: CachedFileSummary[];
}

export interface AiProposal {
  path: string;
  full_path: string;
  original: string;
  proposed: string;
  added: number;
  removed: number;
  warning: string | null;
  status?: "pending" | "applied" | "rejected";
  snapshotId?: string;
}

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  attachments?: ChatAttachment[];
  proposals?: AiProposal[];
}
