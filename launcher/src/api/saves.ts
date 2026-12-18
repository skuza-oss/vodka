import { invoke } from '@tauri-apps/api/core'
import type { SaveSource } from '../types'

// `profile` is the save profile a call works on (empty: the default one).

// All dates are Unix seconds. Labels come from the save itself and may be absent.
export interface CurrentSaves {
  dataDir: string
  path: string
  slots: number
  newest: number | null
  label: string | null
}

export interface SaveBackup {
  id: string
  path: string
  created: number
  slots: number
  reason: string
}

export interface SaveSlot {
  profile: string
  title: string
  name: string
}

export interface ImportPreview {
  source: string
  dataDir: string
  /** The save profile the import goes into. */
  profile: string
  slots: number
  newest: number | null
  currentNewest: number | null
  older: boolean
  replacedSlots: SaveSlot[]
}

export interface ImportResult {
  slots: number
  files: number
  /** Null on a first import with no existing saves directory. */
  backupId: string | null
  message: string
}

export const currentSaves = (dataDir: string, profile: string) =>
  invoke<CurrentSaves>('current_saves', { dataDir, profile })

export const findSaves = (dataDir: string, extra: string | null = null) =>
  invoke<(SaveSource & { chosen: boolean })[]>('find_saves', { dataDir, extra })

export const previewSaveImport = (dataDir: string, profile: string, source: string) =>
  invoke<ImportPreview>('preview_save_import', { dataDir, source, profile })

/** Pass the confirmed preview unchanged. A changed comparison requires another review. */
export const importSaves = (preview: ImportPreview, label: string | null = null) =>
  invoke<ImportResult>('import_save_slots', { preview, label })

export const backupSaves = (dataDir: string, profile: string) =>
  invoke<SaveBackup>('backup_saves', { dataDir, profile })

export const listSaveBackups = (dataDir: string, profile: string) =>
  invoke<SaveBackup[]>('list_save_backups', { dataDir, profile })

/** Returns the undo backup ID, or null if there was no active tree. */
export const restoreSaves = (dataDir: string, profile: string, backupId: string) =>
  invoke<string | null>('restore_saves', { dataDir, profile, backupId })

export const openSavesFolder = (dataDir: string, profile: string, backupId: string | null = null) =>
  invoke<void>('open_saves_folder', { dataDir, profile, backupId })
