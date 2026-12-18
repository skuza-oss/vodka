/* ============================================================================
 * SAVE PROFILES (Play screen)
 *
 * Each save profile keeps its own story saves, mods and in-game options. The
 * graphics settings are shared: a save profile can link one of the settings
 * profiles of `../profiles.ts`, which picking the save profile switches to.
 * ============================================================================ */

import { invoke } from '@tauri-apps/api/core'
import { open, save } from '@tauri-apps/plugin-dialog'
import { icons } from '../controls'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import { saveConfig } from '../persistence'
import { editProfile, refreshProfileControls } from '../profiles'
import { el } from '../render'
import { state } from '../state'
import type { LaunchOptions, SaveProfile, Values } from '../types'
import { esc } from '../ui'

/** `import_save_profile`'s answer. */
interface Imported {
  name: string
  message: string
  /** The settings profile a full export carried, to add and link. */
  settingsProfile: { name: string; launch: LaunchOptions; settings: Values } | null
}

let saveProfiles: SaveProfile[] | null = null
let profileEdit: { mode: 'new' | 'duplicate' | 'rename'; target: string; value: string; error?: string } | null = null
/** The profile whose manage panel is open (empty: Default), or null. */
let profileManage: string | null = null
let profileDeleteArmed = false
let profileBusy = false
/** Whether a full export takes the profile's own mods. */
let profileExportMods = false
let profileMessage: { text: string; error: boolean } | null = null

/** The save profile that plays (empty: the default one). */
function activeSaveProfile(): string {
  return state.config?.launch.saveProfile ?? ''
}

function saveProfileLabel(name: string): string {
  return name || t('Default')
}

function savesCount(n: number): string {
  if (!n) return t('No saves yet')
  return n === 1 ? t('1 save') : t('{0} saves', n)
}

function modsCount(n: number): string {
  return n === 1 ? t('1 mod') : t('{0} mods', n)
}

function describeProfile(p: SaveProfile | undefined): string {
  if (!p) return t('No saves yet')
  const saves = savesCount(p.slots)
  return p.newest ? t('{0} · last saved {1}', saves, new Date(p.newest * 1000).toLocaleString()) : saves
}

/**
 * Built-in profile icons (16px, stroke), drawn when a profile has no picture:
 * original line art in the spirit of the game's sunny, neon coastal city.
 */
const profileIcons: Record<string, { label: string; svg: string }> = {
  palm: {
    label: 'Palm tree',
    svg: '<path d="M8 14.5c.4-3 .3-5.5-.4-8"/><path d="M7.6 6.5C6.5 4.8 4.6 4.2 2.6 4.9"/><path d="M7.6 6.5c.8-1.9 2.7-2.9 5-2.5"/><path d="M7.6 6.5c-1.8-.1-3.4.9-4.3 2.6"/><path d="M7.6 6.5c2-.5 4 .4 5.3 2.1"/><path d="M7.6 6.5c-.2-1.8-1-3.3-2.4-4.3"/><path d="M5 14.5h6"/>',
  },
  sunset: {
    label: 'Sunset',
    svg: '<path d="M4 9.5a4 4 0 0 1 8 0"/><path d="M2 9.5h12M4 11.8h8M6 13.8h4"/><path d="M8 3v1.3M3.4 5l.9.9M12.6 5l-.9.9"/>',
  },
  car: {
    label: 'Sports car',
    svg: '<path d="M1.8 10.6V9.4c0-.5.3-.9.8-1l2.4-.6 2-1.9c.3-.3.7-.4 1.1-.4h2.3c.5 0 .9.2 1.2.6l1.4 1.7 1 .3c.4.1.6.5.6.9v1.6Z"/><path d="M6.4 7.8h5.8"/><circle cx="4.6" cy="11" r="1.3"/><circle cx="11.4" cy="11" r="1.3"/>',
  },
  boat: {
    label: 'Speedboat',
    svg: '<path d="M1.8 9.5h12l-1.6 2.6H4.2Z"/><path d="M5 9.5l1.6-2.6h3.6l1.4 2.6"/><path d="M1.5 13.8c1 .6 2 .6 3 0s2-.6 3 0 2 .6 3 0 2-.6 3 0"/>',
  },
  cash: {
    label: 'Cash',
    svg: '<rect x="1.8" y="4.5" width="12.4" height="7" rx="1"/><circle cx="8" cy="8" r="1.8"/><path d="M4 6.5v3M12 6.5v3"/>',
  },
  badge: {
    label: 'Police badge',
    svg: '<path d="m8 1.8 1.6 2.4 2.8-.4-.6 2.8L14 8.5l-2.2 1.6.6 2.8-2.8-.4L8 14.9l-1.6-2.4-2.8.4.6-2.8L2 8.5l2.2-1.9-.6-2.8 2.8.4Z"/><circle cx="8" cy="8.3" r="1.6"/>',
  },
  bag: {
    label: 'Money bag',
    svg: '<path d="M6 4.2h4l-1 1.6c2.4 1 4 3.2 4 5.5 0 1.6-1.3 2.7-3 2.7H6c-1.7 0-3-1.1-3-2.7 0-2.3 1.6-4.5 4-5.5Z"/><path d="M6.6 2.4 8 3.4l1.4-1"/><path d="M8.9 8.4c-.3-.4-.8-.6-1.3-.5-.6.1-.9.5-.8 1 .1.9 2.3.6 2.3 1.6 0 .5-.5.9-1.2.9-.5 0-1-.2-1.3-.6M8 7.2v.7M8 11.4v.7"/>',
  },
  flamingo: {
    label: 'Flamingo',
    svg: '<path d="M9.6 3.2c-1-.9-2.6-.4-2.6 1 0 1.5 2.4 2 2.4 3.6"/><path d="m9.6 3.2 1.4.7-1.2.5"/><path d="M9.4 7.8c-2.6-.6-5.4.6-5.9 2.4 2.2.6 4.7.3 6.3-1"/><path d="M7.4 10.6v3.8M7.4 12.2l1.6-.8"/>',
  },
  skull: {
    label: 'Skull',
    svg: '<path d="M8 2a5 5 0 0 0-5 5c0 1.7.8 2.9 2 3.6V13h6v-2.4c1.2-.7 2-1.9 2-3.6a5 5 0 0 0-5-5Z"/><circle cx="6" cy="7.4" r="1"/><circle cx="10" cy="7.4" r="1"/><path d="M7 13v-1.4M9 13v-1.4"/>',
  },
  controller: {
    label: 'Game controller',
    svg: '<path d="M5 5.5h6a3 3 0 0 1 2.9 2.3l.6 2.6a1.6 1.6 0 0 1-2.7 1.5L10.3 10H5.7l-1.5 1.9a1.6 1.6 0 0 1-2.7-1.5l.6-2.6A3 3 0 0 1 5 5.5Z"/><path d="M5 7.3v1.6M4.2 8.1h1.6"/><circle cx="10.6" cy="7.6" r=".4"/><circle cx="11.6" cy="8.6" r=".4"/>',
  },
}

/** The icon a profile without one of its own shows: Default gets the palm. */
const DEFAULT_PROFILE_ICON = 'palm'

/**
 * Profile accent colors, named for the setting (ids kept from the first set,
 * so saved profiles keep their color). All keep white text readable.
 */
const profileColors: Record<string, { label: string; hex: string }> = {
  orange: { label: 'Sunset', hex: '#ee6a2c' },
  pink: { label: 'Flamingo', hex: '#e0457f' },
  violet: { label: 'Neon', hex: '#8a46e8' },
  blue: { label: 'Ocean', hex: '#1f78d1' },
  teal: { label: 'Lagoon', hex: '#0e8f8a' },
  green: { label: 'Palm', hex: '#2b8f4e' },
  gold: { label: 'Gold', hex: '#c08a0c' },
  red: { label: 'Cherry', hex: '#d23a45' },
}

/** The color id a profile shows: its own, else one picked from its name. */
function profileColor(p: SaveProfile): string {
  if (profileColors[p.color]) return p.color
  if (!p.name) return 'orange'
  const ids = Object.keys(profileColors)
  let hash = 0
  for (const ch of p.name) hash = (hash * 31 + ch.codePointAt(0)!) >>> 0
  return ids[hash % ids.length]
}

function profileArt(p: SaveProfile, size: 'lg' | 'sm' = 'lg'): string {
  const hex = profileColors[profileColor(p)].hex
  if (p.picture) {
    return `<span class="save-profile-art ${size} has-picture" style="--tile:${hex}"><img src="${esc(p.picture)}" alt=""></span>`
  }
  const icon = profileIcons[p.icon] ?? (p.name ? null : profileIcons[DEFAULT_PROFILE_ICON])
  const inner = icon
    ? `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icon.svg}</svg>`
    : `<span class="save-profile-initial">${esc([...saveProfileLabel(p.name)][0]?.toUpperCase() ?? '?')}</span>`
  return `<span class="save-profile-art ${size}" style="--tile:${hex}">${inner}</span>`
}

function profileModsLine(p: SaveProfile): string {
  const own = p.mods ? modsCount(p.mods) : ''
  if (p.sharedMods) return own ? t('{0} + shared mods', own) : t('Shared mods')
  return own ? t('Only its {0}', own) : t('No mods')
}

function renderProfileTile(p: SaveProfile, active: string, locked: boolean): string {
  const isActive = p.name === active
  const managing = profileManage === p.name
  const label = saveProfileLabel(p.name)
  return `
    <div class="save-profile-tile${isActive ? ' is-active' : ''}${managing ? ' is-managing' : ''}">
      <button type="button" class="save-profile-pick" role="radio" aria-checked="${isActive}" data-save-profile-pick="${esc(p.name)}"
        aria-label="${esc(label)}: ${esc(describeProfile(p))}"${locked ? ' disabled' : ''}>
        ${profileArt(p)}
        <span class="save-profile-tile-text">
          <span class="save-profile-tile-name">${esc(label)}${isActive ? `<span class="save-profile-active-mark">${icons.check}</span>` : ''}</span>
          <span class="save-profile-tile-meta">${esc(savesCount(p.slots))}</span>
          <span class="save-profile-tile-meta">${esc(profileModsLine(p))}</span>
        </span>
      </button>
      <button type="button" class="save-profile-more" data-save-profile-manage="${esc(p.name)}" aria-expanded="${managing}"
        aria-label="${esc(t('Manage {0}', label))}" title="${esc(t('Picture, mods, rename, delete'))}"${profileBusy ? ' disabled' : ''}>
        <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><circle cx="3.5" cy="8" r="1.3"/><circle cx="8" cy="8" r="1.3"/><circle cx="12.5" cy="8" r="1.3"/></svg>
      </button>
    </div>`
}

function renderProfileEditor(locked: boolean): string {
  if (!profileEdit) return ''
  const target = profileEdit.target
  const verb = esc(
    profileEdit.mode === 'rename'
      ? t('Rename {0}', target)
      : profileEdit.mode === 'duplicate'
        ? t('Copy of {0}', saveProfileLabel(target))
        : t('New profile'),
  )
  const hint = esc(
    profileEdit.error
      ? profileEdit.error
      : profileEdit.mode === 'new'
        ? t('Starts with no saves and no mods of its own, and a copy of the current in-game options.')
        : profileEdit.mode === 'duplicate'
          ? t('Copies the saves, in-game options, picture, mods and linked settings profile into a new profile.')
          : t('Its saves, in-game options, picture and mods move with it.'),
  )
  const dis = locked ? ' disabled' : ''
  return `
    <div class="save-profile-panel save-profile-edit">
      <div class="save-profile-edit-row">
        <label class="quick-label" for="save-profile-name">${verb}</label>
        <input class="input save-profile-input" id="save-profile-name" data-save-profile-name maxlength="40" spellcheck="false"
          value="${esc(profileEdit.value)}" placeholder="${esc(t('e.g. Modded run'))}"${profileEdit.error ? ' aria-invalid="true"' : ''}${dis}>
        <button type="button" class="btn sm primary" data-action="save-profile-commit"${dis}>${icons.check}<span>${t('Save')}</span></button>
        <button type="button" class="btn sm" data-action="save-profile-cancel"${dis}><span>${t('Cancel')}</span></button>
      </div>
      <small class="quick-hint${profileEdit.error ? ' is-error' : ''}">${hint}</small>
    </div>`
}

function renderProfileManager(p: SaveProfile, running: boolean): string {
  const label = saveProfileLabel(p.name)
  const busy = profileBusy ? ' disabled' : ''
  const stopped = profileBusy || running ? ' disabled' : ''
  const color = profileColor(p)
  const iconButtons = [
    ['', p.name ? 'Initial' : profileIcons[DEFAULT_PROFILE_ICON].label],
    ...Object.entries(profileIcons)
      .filter(([id]) => p.name || id !== DEFAULT_PROFILE_ICON)
      .map(([id, icon]) => [id, icon.label]),
  ]
    .map(([id, iconName]) => {
      const title = t(iconName)
      const pressed = !p.picture && (p.icon === id || (!profileIcons[p.icon] && id === ''))
      const preview = profileArt({ ...p, picture: null, icon: id }, 'sm')
      return `<button type="button" class="save-profile-choice" data-save-profile-icon="${esc(id)}" aria-pressed="${pressed}" title="${esc(title)}" aria-label="${esc(title)}"${busy}>${preview}</button>`
    })
    .join('')
  const swatches = Object.entries(profileColors)
    .map(
      ([id, c]) =>
        `<button type="button" class="save-profile-swatch" data-save-profile-color="${id}" aria-pressed="${id === color}" title="${esc(t(c.label))}" aria-label="${esc(t(c.label))}" style="--tile:${c.hex}"${busy}></button>`,
    )
    .join('')
  const deleting = profileDeleteArmed
  return `
    <div class="save-profile-panel" role="region" aria-label="${esc(t('Manage {0}', label))}">
      <div class="save-profile-panel-head">
        ${profileArt(p, 'sm')}
        <div class="save-profile-panel-title">
          <span class="quick-label">${esc(label)}</span>
          <small class="quick-hint">${esc(describeProfile(p))}</small>
        </div>
        <button type="button" class="btn sm ghost" data-action="save-profile-close-manage" aria-label="${esc(t('Close'))}">${icons.close}</button>
      </div>

      <div class="save-profile-panel-grid">
        <div class="save-profile-panel-section">
          <span class="save-profile-section-label">${t('Picture')}</span>
          <div class="save-profile-choices">${iconButtons}</div>
          <div class="save-profile-swatches">${swatches}</div>
          <div class="save-profile-row-actions">
            <button type="button" class="btn sm" data-action="save-profile-picture"${busy}>${icons.upload}<span>${p.picture ? t('Change image…') : t('Use your own image…')}</span></button>
            ${p.picture ? `<button type="button" class="btn sm" data-action="save-profile-picture-clear"${busy}><span>${t('Remove image')}</span></button>` : ''}
          </div>
          <small class="quick-hint">${t('PNG, JPEG, WebP or GIF up to 4 MB. A copy is kept with the profile.')}</small>
        </div>

        <div class="save-profile-panel-section">
          <span class="save-profile-section-label">${t('Settings profile')}</span>
          ${renderSettingsLink(p, stopped)}
          <small class="quick-hint">${t('Picking this save profile also switches to this settings profile.')}</small>
        </div>

        <div class="save-profile-panel-section">
          <span class="save-profile-section-label">${t('Mods')}</span>
          <div class="save-profile-row-actions">
            <button type="button" class="btn sm" data-action="save-profile-open-mods"${busy}>${icons.folder}<span>${t('Open mods folder')}</span></button>
            <span class="quick-hint">${p.mods ? t('{0} of its own', modsCount(p.mods)) : t('No mods of its own yet')}</span>
          </div>
          <div class="save-profile-shared">
            <span class="quick-hint">${t('Also load the shared mods (the {0} folder beside vodka.exe)', '<code>mods</code>')}</span>
            <div class="segmented" role="group" aria-label="${esc(t('Shared mods'))}">
              <button type="button" class="seg-btn" data-save-profile-shared="1" aria-pressed="${p.sharedMods}"${stopped}>${t('On')}</button>
              <button type="button" class="seg-btn" data-save-profile-shared="0" aria-pressed="${!p.sharedMods}"${stopped}>${t('Off')}</button>
            </div>
          </div>
          <small class="quick-hint">${t('Turn shared mods off for a clean, unmodded playthrough. Updates never touch either mods folder.')}</small>
        </div>

        <div class="save-profile-panel-section save-profile-export">
          <span class="save-profile-section-label">${t('Export to ZIP')}</span>
          <div class="save-profile-row-actions">
            <button type="button" class="btn sm" data-action="save-profile-export-saves"${stopped} title="${esc(t("Only the story saves, as the game's saves folder"))}">${icons.download}<span>${t('Export saves…')}</span></button>
            <button type="button" class="btn sm" data-action="save-profile-export-full"${stopped} title="${esc(t("Saves plus the linked settings profile, in-game options and picture"))}">${icons.download}<span>${t('Export full VODKA profile…')}</span></button>
            <label class="save-profile-check"><input type="checkbox" data-save-profile-export-mods${profileExportMods ? ' checked' : ''}${stopped}> ${t('Include its mods in the full export')}</label>
          </div>
          <small class="quick-hint">${t('<b>Saves</b> is the standard export: just the story saves, to back up or copy anywhere. <b>Full VODKA profile</b> also takes the linked settings profile, in-game options and picture, and imports as a complete profile.')}</small>
        </div>
      </div>

      <div class="save-profile-panel-foot">
        <button type="button" class="btn sm" data-action="save-profile-duplicate"${stopped}>${icons.copy}<span>${t('Duplicate')}</span></button>
        ${p.name ? `<button type="button" class="btn sm" data-action="save-profile-rename"${stopped}><span>${t('Rename')}</span></button>` : ''}
        ${
          p.name
            ? `<button type="button" class="btn sm${deleting ? ' danger' : ''}" data-action="save-profile-delete"${stopped}
                title="${esc(t('Moves the profile to profiles-deleted in your data folder; nothing is erased'))}"><span>${deleting ? t('Confirm delete') : t('Delete')}</span></button>
               ${deleting ? `<button type="button" class="btn sm" data-action="save-profile-cancel"><span>${t('Keep')}</span></button>` : ''}`
            : `<small class="quick-hint">${t('The default profile uses your usual saves folder, so it cannot be renamed or deleted.')}</small>`
        }
      </div>
    </div>`
}

function renderSaveProfilesInner(): string {
  const active = activeSaveProfile()
  const list = saveProfiles ?? []
  const current = list.find(p => p.name === active)
  const running = !!state.process?.active
  const locked = running || profileBusy || saveProfiles === null
  const missing = saveProfiles !== null && !!active && !current

  const hint = missing
    ? esc(t('{0} is no longer in your data folder. Pick another profile before playing.', active))
    : running
      ? t('Stop the game to switch or change profiles.')
      : t('Each profile keeps its own story saves, mods and in-game options. Link a settings profile to switch graphics settings with it.')

  const tiles = saveProfiles === null
    ? `<div class="save-profile-tile is-loading"><span class="quick-hint">${t('Loading profiles…')}</span></div>`
    : list.map(p => renderProfileTile(p, active, locked)).join('')
  const add = `
    <button type="button" class="save-profile-tile save-profile-add" data-action="save-profile-new"${locked ? ' disabled' : ''}>
      <span class="save-profile-add-plus" aria-hidden="true">+</span><span>${t('New profile')}</span>
    </button>`

  const managed = profileManage !== null ? list.find(p => p.name === profileManage) : undefined
  const panel = profileEdit ? renderProfileEditor(locked) : managed ? renderProfileManager(managed, running) : ''
  const message = profileMessage
    ? `<p class="save-profile-note${profileMessage.error ? ' is-error' : ''}">${esc(profileMessage.text)}</p>`
    : ''
  return `
    <div class="section-head save-profile-head">
      <div>
        <h2 class="section-title">${t('Saves profile')}</h2>
        <small class="quick-hint${missing ? ' is-error' : ''}">${hint}</small>
      </div>
      <button type="button" class="btn sm" data-action="save-profile-import"${profileBusy || saveProfiles === null ? ' disabled' : ''} title="${esc(t('Make a new profile from a VODKA export or a ZIP of game saves'))}">${icons.upload}<span>${t('Import ZIP…')}</span></button>
    </div>
    <div class="save-profile-strip" role="radiogroup" aria-label="${esc(t('Save profiles'))}">${tiles}${add}</div>
    ${panel}${message}`
}

/** The Play screen's card. */
function renderSaveProfilesCard(): string {
  return `<section class="quick-card save-profile-card" id="save-profiles-card" aria-label="${esc(t('Saves profile'))}">${renderSaveProfilesInner()}</section>`
}

/** `base`, or `base (2)`, `base (3)`... whichever no settings profile has. */
function freeSettingsName(base: string): string {
  const names = [state.config.activeProfile, ...Object.keys(state.config.profiles)].map(name => name.toLowerCase())
  const taken = (name: string) => name.toLowerCase() === 'default' || names.includes(name.toLowerCase())
  if (!taken(base)) return base
  for (let index = 2; ; index++) {
    const suffix = ` (${index})`
    const name = [...base].slice(0, 40 - suffix.length).join('').trimEnd() + suffix
    if (!taken(name)) return name
  }
}

/** Whether settings profile `name` exists (Default always does). */
function settingsProfileExists(name: string): boolean {
  return name === 'Default' || name === state.config.activeProfile || Object.hasOwn(state.config.profiles, name)
}

function settingsProfileLabel(name: string): string {
  return name === 'Default' ? t('Default') : name
}

/** The manage panel's choice of settings profile to switch to with `p`. */
function renderSettingsLink(p: SaveProfile, disabled: string): string {
  const names = new Set([state.config.activeProfile, ...Object.keys(state.config.profiles)])
  names.delete('Default')
  const options = ['Default', ...[...names].sort((a, b) => a.localeCompare(b))]
    .map(name => `<option value="${esc(name)}"${name === p.settingsProfile ? ' selected' : ''}>${esc(settingsProfileLabel(name))}</option>`)
  // A link to a settings profile that is gone stays visible until changed.
  const missing = p.settingsProfile && !settingsProfileExists(p.settingsProfile)
    ? `<option value="${esc(p.settingsProfile)}" selected>${esc(t('{0} (missing)', p.settingsProfile))}</option>`
    : ''
  return `<div class="select-wrap">
    <select class="select-native" data-save-profile-settings aria-label="${esc(t('Settings profile'))}"${disabled}>
      <option value=""${p.settingsProfile ? '' : ' selected'}>${esc(t('None: keep the current settings'))}</option>
      ${options.join('')}${missing}
    </select>
    <span class="select-chevron" aria-hidden="true">${icons.chevron}</span>
  </div>`
}

/** Switches to the settings profile save profile `name` links, if any. */
async function followSettingsLink(name: string): Promise<void> {
  const link = saveProfiles?.find(p => p.name === name)?.settingsProfile ?? ''
  if (link && settingsProfileExists(link) && link !== state.config.activeProfile) {
    await editProfile({ kind: 'select', name: link })
  }
}

async function linkSettingsProfile(link: string): Promise<void> {
  const name = profileManage
  if (name === null) return
  await changeManagedProfile((target, dataDir) => invoke('set_save_profile_settings', { dataDir, name: target, link }))
  if (name === activeSaveProfile()) await followSettingsLink(name)
}

function drawSaveProfiles(): void {
  const host = el('save-profiles-card')
  if (!host) return
  const focused = document.activeElement?.id === 'save-profile-name'
  host.innerHTML = renderSaveProfilesInner()
  if (focused || profileEdit) {
    const input = el<HTMLInputElement>('save-profile-name')
    if (input) {
      input.focus()
      input.setSelectionRange(input.value.length, input.value.length)
    }
  }
}

async function refreshSaveProfiles(): Promise<void> {
  if (!state.config.paths.dataDir) return
  try {
    saveProfiles = await invoke<SaveProfile[]>('list_save_profiles', { dataDir: state.config.paths.dataDir })
    if (profileManage !== null && !saveProfiles.some(p => p.name === profileManage)) profileManage = null
  } catch (error) {
    saveProfiles = []
    profileMessage = { text: String(error), error: true }
  }
  drawSaveProfiles()
}

/** Forgets the listed profiles, as when the data folder changes. */
function resetSaveProfiles(): void {
  saveProfiles = null
  profileManage = null
  profileEdit = null
}

async function selectSaveProfile(name: string): Promise<void> {
  if (name === activeSaveProfile()) return
  state.config.launch.saveProfile = name
  profileDeleteArmed = false
  if (profileManage !== null) profileManage = name
  profileMessage = {
    text: t('Next time you press Play, the game loads the saves and mods of {0}.', saveProfileLabel(name)),
    error: false,
  }
  drawSaveProfiles()
  // The Saves page shows the active profile's saves.
  state.saveOverview = undefined
  state.saveUndo = undefined
  await saveConfig(`Save profile: ${saveProfileLabel(name)}`)
  // The linked settings profile comes with it.
  await followSettingsLink(name)
}

/** Runs a change to profile `profileManage`, then lists the profiles again. */
async function changeManagedProfile(work: (name: string, dataDir: string) => Promise<unknown>, done?: string): Promise<void> {
  if (profileManage === null) return
  profileBusy = true
  drawSaveProfiles()
  try {
    await work(profileManage, state.config.paths.dataDir)
    profileMessage = done ? { text: done, error: false } : null
  } catch (error) {
    profileMessage = { text: String(error), error: true }
  } finally {
    profileBusy = false
    await refreshSaveProfiles()
  }
}

async function setProfileLook(change: { icon?: string; color?: string }): Promise<void> {
  const p = saveProfiles?.find(x => x.name === profileManage)
  if (!p) return
  const icon = change.icon ?? p.icon
  const color = change.color ?? profileColor(p)
  await changeManagedProfile(async (name, dataDir) => {
    await invoke('set_save_profile_look', { dataDir, name, icon, color })
    // Picking a built-in icon replaces the player's own picture.
    if (change.icon !== undefined && p.picture) await invoke('set_save_profile_picture', { dataDir, name, path: null })
  })
}

/** Writes the managed profile to a ZIP file the player picks. */
async function exportManagedProfile(kind: 'saves' | 'full'): Promise<void> {
  if (profileManage === null) return
  const name = profileManage
  const label = saveProfileLabel(name)
  const path = await save({
    title: kind === 'saves' ? t('Export the saves of {0}', label) : t('Export {0} as a full VODKA profile', label),
    defaultPath: `${label} ${kind === 'saves' ? 'saves' : 'profile'}.zip`,
    filters: [{ name: t('ZIP file'), extensions: ['zip'] }],
  })
  if (!path) return
  profileBusy = true
  profileMessage = { text: t('Exporting…'), error: false }
  drawSaveProfiles()
  try {
    const text = await invoke<string>('export_save_profile', {
      dataDir: state.config.paths.dataDir,
      name,
      kind,
      withMods: kind === 'full' && profileExportMods,
      path,
      // A full export carries the linked settings profile.
      config: state.config,
    })
    profileMessage = { text, error: false }
  } catch (error) {
    profileMessage = { text: String(error), error: true }
  } finally {
    profileBusy = false
    drawSaveProfiles()
  }
}

/** Makes a new profile from a ZIP file the player picks. */
async function importProfileZip(): Promise<void> {
  const chosen = await open({
    title: t('Import saves or a VODKA profile'),
    multiple: false,
    directory: false,
    filters: [{ name: t('ZIP file'), extensions: ['zip'] }],
  })
  if (typeof chosen !== 'string') return
  profileBusy = true
  profileEdit = null
  profileMessage = { text: t('Importing…'), error: false }
  drawSaveProfiles()
  try {
    const dataDir = state.config.paths.dataDir
    const imported = await invoke<Imported>('import_save_profile', {
      dataDir,
      path: chosen,
      launch: state.config.launch,
    })
    let text = t('{0} Click its card to play it.', imported.message)
    const carried = imported.settingsProfile
    if (carried) {
      // Added beside the player's own settings profiles, never over one.
      const link = freeSettingsName(carried.name)
      state.config.profiles = { ...state.config.profiles, [link]: { launch: carried.launch, settings: carried.settings } }
      await saveConfig(`Settings profile: ${link}`)
      await invoke('set_save_profile_settings', { dataDir, name: imported.name, link })
      refreshProfileControls()
      text += ' ' + t('Its settings were added as the settings profile {0}.', link)
    }
    await refreshSaveProfiles()
    profileManage = imported.name
    profileDeleteArmed = false
    profileMessage = { text, error: false }
  } catch (error) {
    profileMessage = { text: String(error), error: true }
  } finally {
    profileBusy = false
    drawSaveProfiles()
  }
}

async function pickProfilePicture(): Promise<void> {
  const chosen = await open({
    title: t('Pick a picture for this profile'),
    multiple: false,
    directory: false,
    filters: [{ name: t('Images'), extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
  })
  if (typeof chosen !== 'string') return
  await changeManagedProfile((name, dataDir) => invoke('set_save_profile_picture', { dataDir, name, path: chosen }))
}

async function commitProfileEdit(): Promise<void> {
  if (!profileEdit) return
  const input = el<HTMLInputElement>('save-profile-name')
  if (input) profileEdit.value = input.value
  const dataDir = state.config.paths.dataDir
  const active = activeSaveProfile()
  const target = profileEdit.target
  profileBusy = true
  drawSaveProfiles()
  try {
    let name: string
    if (profileEdit.mode === 'rename') {
      name = await invoke<string>('rename_save_profile', { dataDir, from: target, to: profileEdit.value })
      profileMessage = { text: t('Renamed {0} to {1}.', target, name), error: false }
      if (target === active) {
        state.config.launch.saveProfile = name
        await saveConfig(`Save profile: ${name}`)
      }
    } else {
      const copyFrom = profileEdit.mode === 'duplicate' ? target : null
      name = await invoke<string>('create_save_profile', { dataDir, name: profileEdit.value, copyFrom, optionsFrom: active })
      profileMessage = {
        text:
          copyFrom !== null
            ? t("Made {0} with a copy of {1}'s saves, picture and mods. It is now the active profile.", name, saveProfileLabel(copyFrom))
            : t('Made {0}. The game starts it with no saves. It is now the active profile.', name),
        error: false,
      }
      state.config.launch.saveProfile = name
      state.saveOverview = undefined
      await saveConfig(`Save profile: ${name}`)
    }
    profileEdit = null
    profileManage = name
    await refreshSaveProfiles()
    // A copy keeps its source's settings profile link.
    if (name === activeSaveProfile()) await followSettingsLink(name)
  } catch (error) {
    if (profileEdit) profileEdit.error = String(error)
  } finally {
    profileBusy = false
    drawSaveProfiles()
  }
}

async function deleteManagedProfile(): Promise<void> {
  const name = profileManage
  if (!name) return
  const wasActive = name === activeSaveProfile()
  profileBusy = true
  drawSaveProfiles()
  try {
    const text = await invoke<string>('delete_save_profile', { dataDir: state.config.paths.dataDir, name })
    profileMessage = { text: wasActive ? t('{0}. Switched to Default.', text) : `${text}.`, error: false }
    profileManage = null
    if (wasActive) {
      state.config.launch.saveProfile = ''
      state.saveOverview = undefined
      await saveConfig('Save profile: Default')
    }
    await refreshSaveProfiles()
    if (wasActive) await followSettingsLink('')
  } catch (error) {
    profileMessage = { text: String(error), error: true }
  } finally {
    profileDeleteArmed = false
    profileBusy = false
    drawSaveProfiles()
  }
}

/** The `save-profile-*` actions of the card's buttons. */
async function runSaveProfileAction(name: string): Promise<void> {
  switch (name) {
    case 'save-profile-new':
    case 'save-profile-duplicate':
    case 'save-profile-rename': {
      const target = name === 'save-profile-new' ? '' : profileManage ?? activeSaveProfile()
      const mode = name === 'save-profile-new' ? 'new' : name === 'save-profile-duplicate' ? 'duplicate' : 'rename'
      const value =
        mode === 'rename'
          ? target
          : mode === 'duplicate'
            ? await invoke<string>('free_save_profile_name', { dataDir: state.config.paths.dataDir, base: `${saveProfileLabel(target)} copy` })
            : ''
      profileEdit = { mode, target, value }
      profileDeleteArmed = false
      profileMessage = null
      drawSaveProfiles()
      break
    }
    case 'save-profile-cancel':
      profileEdit = null
      profileDeleteArmed = false
      drawSaveProfiles()
      break
    case 'save-profile-commit':
      await commitProfileEdit()
      break
    case 'save-profile-close-manage':
      profileManage = null
      profileDeleteArmed = false
      drawSaveProfiles()
      break
    case 'save-profile-picture':
      await pickProfilePicture()
      break
    case 'save-profile-picture-clear':
      await changeManagedProfile((target, dataDir) => invoke('set_save_profile_picture', { dataDir, name: target, path: null }))
      break
    case 'save-profile-export-saves':
      await exportManagedProfile('saves')
      break
    case 'save-profile-export-full':
      await exportManagedProfile('full')
      break
    case 'save-profile-import':
      await importProfileZip()
      break
    case 'save-profile-open-mods':
      if (profileManage !== null) {
        try {
          await invoke('open_save_profile_mods', { dataDir: state.config.paths.dataDir, name: profileManage })
          await refreshSaveProfiles()
        } catch (error) {
          profileMessage = { text: String(error), error: true }
          drawSaveProfiles()
        }
      }
      break
    case 'save-profile-delete':
      if (profileDeleteArmed) {
        await deleteManagedProfile()
      } else if (profileManage) {
        profileDeleteArmed = true
        profileMessage = {
          text: t('Click again to delete {0}. Its saves, picture and mods move to the profiles-deleted folder in your data folder, so you can still get them back.', profileManage),
          error: false,
        }
        drawSaveProfiles()
      }
      break
  }
}

/**
 * Starts the work of a click on one of the card's data-attribute buttons;
 * false at once if it is not one, so other buttons are not delayed.
 */
function handleSaveProfileClick(button: HTMLElement): boolean {
  const data = button.dataset
  const run = (work: Promise<unknown>) => void work.catch(error => setNotice(error, true))
  if (data.saveProfilePick !== undefined) {
    run(selectSaveProfile(data.saveProfilePick))
  } else if (data.saveProfileManage !== undefined) {
    const target = data.saveProfileManage
    profileManage = profileManage === target ? null : target
    profileEdit = null
    profileDeleteArmed = false
    profileMessage = null
    drawSaveProfiles()
  } else if (data.saveProfileIcon !== undefined) {
    run(setProfileLook({ icon: data.saveProfileIcon }))
  } else if (data.saveProfileColor !== undefined) {
    run(setProfileLook({ color: data.saveProfileColor }))
  } else if (data.saveProfileShared !== undefined) {
    const shared = data.saveProfileShared === '1'
    run(changeManagedProfile(
      (target, dataDir) => invoke('set_save_profile_shared_mods', { dataDir, name: target, shared }),
      shared ? 'Shared mods load for this profile too.' : "Only this profile's own mods load now.",
    ))
  } else {
    return false
  }
  return true
}

/** Handles a change on the card's inputs; false if it is not one. */
function handleSaveProfileChange(target: HTMLElement): boolean {
  if (target.dataset.saveProfileExportMods !== undefined && target instanceof HTMLInputElement) {
    profileExportMods = target.checked
    return true
  }
  if (target.dataset.saveProfileSettings !== undefined && target instanceof HTMLSelectElement) {
    void linkSettingsProfile(target.value).catch(error => setNotice(error, true))
    return true
  }
  return false
}

/** Enter and Escape in the name field; true if the key was handled. */
function handleSaveProfileKey(event: KeyboardEvent): boolean {
  const typing = event.target as HTMLElement | null
  if (typing?.dataset?.saveProfileName === undefined || !profileEdit) return false
  if (event.key === 'Enter') {
    event.preventDefault()
    void commitProfileEdit()
    return true
  }
  if (event.key === 'Escape') {
    event.preventDefault()
    profileEdit = null
    drawSaveProfiles()
    return true
  }
  return false
}

export {
  activeSaveProfile,
  drawSaveProfiles,
  handleSaveProfileChange,
  handleSaveProfileClick,
  handleSaveProfileKey,
  saveProfileLabel,
  refreshSaveProfiles,
  renderSaveProfilesCard,
  resetSaveProfiles,
  runSaveProfileAction,
}
