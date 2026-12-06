import { save } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from '@/lib/ipc';

export function formatBackupFilename(date = new Date()): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `starbond-atlas-backup-${y}${m}${d}.json`;
}

export function extractFileBasename(filePath: string): string {
  const normalized = filePath.replace(/\\/g, '/').replace(/\/+$/, '');
  const idx = normalized.lastIndexOf('/');
  return idx >= 0 ? normalized.slice(idx + 1) : normalized;
}

export async function pickBackupExportPath(): Promise<string | null> {
  const defaultPath = formatBackupFilename();
  if (!isTauriRuntime()) {
    return defaultPath;
  }
  const chosen = await save({
    title: '导出星原探索地图进度备份',
    defaultPath,
    filters: [{ name: '星原探索地图备份', extensions: ['json'] }],
  });
  return typeof chosen === 'string' && chosen.trim().length > 0 ? chosen : null;
}
